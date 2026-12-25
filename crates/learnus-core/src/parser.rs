//! One DOM parser for all clients.
use crate::{Fault, HOME, HOST, Result, limits::*, model::*, policy::digest, terms};
use reqwest::Url;
use scraper::{ElementRef, Html, Selector};
use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;

pub(crate) fn host_safe(u: &Url) -> bool {
    u.scheme() == "https" && u.port().is_none() && u.username().is_empty() && u.password().is_none()
}
/// True for the two approved HTTPS origins of the interactive school WebView.
#[cfg(feature = "archive")]
pub fn login_origin(u: &Url) -> bool {
    host_safe(u) && matches!(u.host_str(), Some(HOST | "infra.yonsei.ac.kr"))
}
/// Check the school origin and sensitive route exclusions. Transport also checks exact routes.
pub fn allowed(u: &Url) -> Result<()> {
    if u.as_str().len() > MAX_LINK_BYTES {
        return Err(Fault::Limit);
    }
    if !host_safe(u) {
        return Err(Fault::Restricted);
    }
    if u.host_str() == Some("infra.yonsei.ac.kr") {
        return Err(Fault::Auth);
    }
    if u.host_str() != Some(HOST) {
        return Err(Fault::Restricted);
    }
    let path = percent_encoding::percent_decode_str(u.path())
        .decode_utf8_lossy()
        .to_ascii_lowercase();
    if path.contains(['%', '\\', '\0'])
        || path.split('/').any(|s| s == ".." || s == ".")
        || u.query_pairs().any(|(k, _)| {
            matches!(
                k.to_ascii_lowercase().as_str(),
                "sesskey"
                    | "action"
                    | "delete"
                    | "edit"
                    | "submit"
                    | "logout"
                    | "redirect"
                    | "returnurl"
                    | "redirect_uri"
            )
        })
    {
        return Err(Fault::Restricted);
    }
    if ["/login", "/passni/", "/sso/"]
        .iter()
        .any(|p| path.contains(p))
    {
        return Err(Fault::Auth);
    }
    Ok(())
}
pub fn join(base: &Url, href: &str) -> Result<Url> {
    if href.contains(['\\', '\r', '\n', '\0']) {
        return Err(Fault::Restricted);
    }
    if href.trim().is_empty() {
        return Err(Fault::Parse);
    }
    let url = base.join(href).map_err(|_| Fault::Restricted)?;
    allowed(&url)?;
    Ok(url)
}

// All selectors are source literals. Cache by worker, never by page input.
// scraper selectors use non-atomic reference counts, so avoid global locking.
pub(crate) fn selector(css: &'static str) -> std::rc::Rc<Selector> {
    use std::{cell::RefCell, collections::HashMap, rc::Rc};
    thread_local! {
        static CSS:RefCell<HashMap<&'static str,Rc<Selector>>>=RefCell::default();
    }
    CSS.with(|cache| {
        Rc::clone(
            cache
                .borrow_mut()
                .entry(css)
                .or_insert_with(|| Rc::new(Selector::parse(css).expect("constant selector"))),
        )
    })
}
pub(crate) fn first<'a>(el: ElementRef<'a>, css: &'static str) -> Option<ElementRef<'a>> {
    el.select(&selector(css)).next()
}
pub(crate) fn text(el: ElementRef<'_>) -> String {
    visible_text(el, false)
}
// Older course themes sometimes nest the submission table in the general
// assignment box. Do not include private filenames in the assignment body.
fn submission_area(el: ElementRef<'_>) -> bool {
    el.value().attrs().any(|(key, value)| match key {
        "class" => value.split_ascii_whitespace().any(|name| {
            matches!(
                name,
                "submissionstatustable"
                    | "fileuploadsubmission"
                    | "submissionlinks"
                    | "submissionfull"
            )
        }),
        "href" => submission_url(value),
        _ => false,
    })
}

const MAX_NESTING: usize = 96;

// Inspect the existing attributes in a single pass. Most wrappers have zero
// or one attribute. Looking up all possible names interns each one per node.
fn hidden_attribute(key: &str, value: &str) -> bool {
    match key {
        "hidden" => true,
        "aria-hidden" => value.trim().eq_ignore_ascii_case("true"),
        "class" => value
            .split_ascii_whitespace()
            .any(|c| matches!(c, "accesshide" | "sr-only" | "d-none")),
        "style" => value
            .split(';')
            .filter_map(|rule| rule.split_once(':'))
            .any(|(key, value)| {
                let value = value.split('!').next().unwrap_or_default().trim();
                key.trim().eq_ignore_ascii_case("display") && value.eq_ignore_ascii_case("none")
                    || key.trim().eq_ignore_ascii_case("visibility")
                        && value.eq_ignore_ascii_case("hidden")
            }),
        _ => false,
    }
}

fn hidden(el: ElementRef<'_>) -> bool {
    el.value().attrs().any(|(k, v)| hidden_attribute(k, v))
}

fn blocked(el: ElementRef<'_>) -> bool {
    std::iter::once(el)
        .chain(el.ancestors().filter_map(ElementRef::wrap))
        .enumerate()
        .any(|(depth, node)| {
            depth > MAX_NESTING
                || node.value().attrs().any(|(key, value)| match key {
                    "disabled" | "data-drm" => true,
                    "aria-disabled" => value.trim().eq_ignore_ascii_case("true"),
                    "data-download" => value.trim().eq_ignore_ascii_case("false"),
                    "data-region" => value.trim().eq_ignore_ascii_case("access-restricted"),
                    "controlslist" => value
                        .split_ascii_whitespace()
                        .any(|s| s.eq_ignore_ascii_case("nodownload")),
                    _ => hidden_attribute(key, value),
                })
        })
}

fn check_label(label: &str) -> Result<()> {
    if label.len() > MAX_LABEL_BYTES {
        return Err(Fault::Limit);
    }
    Ok(())
}
pub(crate) fn submission_url(href: &str) -> bool {
    let path = percent_encoding::percent_decode_str(href)
        .decode_utf8_lossy()
        .to_ascii_lowercase();
    path.split(['/', '?', '&', '=']).any(|segment| {
        segment.starts_with("assignsubmission_")
            || matches!(
                segment,
                "submission" | "submission_files" | "submission_file"
            )
    })
}
// Scrape display text only. A page may echo a signed link as its own label.
fn display(value: &str) -> String {
    if value.contains(['=', ':', '%', '/', ' ']) {
        let decoded = percent_encoding::percent_decode_str(value)
            .decode_utf8_lossy()
            .to_ascii_lowercase();
        let sensitive_field = decoded.match_indices(['=', ':']).any(|(pos, _)| {
            let key = decoded[..pos]
                .trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\''));
            [
                "token",
                "signature",
                "sesskey",
                "cookie",
                "password",
                "authorization",
                "client_secret",
                "x-amz-credential",
                "api_key",
                "apikey",
            ]
            .iter()
            .any(|name| key.ends_with(name))
        });
        if sensitive_field
            || ["bearer ", "/login/", "/sso/", "/passni/", "moodlesession"]
                .iter()
                .any(|p| decoded.contains(p))
            || (decoded.contains("://") && decoded.contains('?'))
        {
            return "[redacted]".into();
        }
    }
    value.nfc().collect()
}
fn visible_text(el: ElementRef<'_>, exclude_submissions: bool) -> String {
    let raw = el
        .descendants()
        .filter_map(|n| {
            let t = n.value().as_text()?;
            if n.ancestors()
                .filter_map(ElementRef::wrap)
                .enumerate()
                .any(|(depth, p)| {
                    depth > MAX_NESTING
                        || hidden(p)
                        || (exclude_submissions && submission_area(p))
                        || matches!(
                            p.value().name(),
                            "script" | "style" | "noscript" | "template" | "iframe"
                        )
                })
            {
                return None;
            }
            Some(t.trim())
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    display(&raw)
}
fn title(el: ElementRef<'_>, css: &'static str) -> Option<String> {
    first(el, css).map(text).filter(|s| !s.is_empty())
}

// Render text boundaries, never the site's executable HTML. In particular,
// Moodle editors often serialize an entire announcement on one source line.
fn body_text(el: ElementRef<'_>, exclude_submissions: bool) -> String {
    fn visit(el: ElementRef<'_>, exclude: bool, out: &mut String, depth: usize) {
        let tag = el.value().name();
        if depth > MAX_NESTING
            || (exclude && submission_area(el))
            || hidden(el)
            || matches!(
                tag,
                "script" | "style" | "noscript" | "template" | "iframe" | "object" | "svg" | "head"
            )
        {
            return;
        }
        if tag == "br" {
            if !out.ends_with("\n\n") {
                out.push('\n')
            }
            return;
        }
        let block = matches!(
            tag,
            "p" | "div"
                | "li"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "tr"
                | "ul"
                | "ol"
                | "pre"
                | "blockquote"
                | "section"
                | "table"
                | "caption"
                | "hr"
        );
        if block && !out.is_empty() && !out.ends_with('\n') {
            out.push('\n')
        }
        let start = out.len();
        if matches!(tag, "td" | "th") && !out.is_empty() && !out.ends_with('\n') {
            out.push('\t')
        }
        for child in el.children() {
            if let Some(n) = ElementRef::wrap(child) {
                visit(n, exclude, out, depth + 1)
            } else if let Some(t) = child.value().as_text() {
                if tag == "pre" {
                    out.push_str(t);
                    continue;
                }
                let mut space = false;
                for ch in t.chars() {
                    if ch.is_whitespace() {
                        space = true;
                        continue;
                    }
                    if space && !out.is_empty() && !out.ends_with([' ', '\t', '\n']) {
                        out.push(' ')
                    }
                    if !ch.is_control() {
                        out.push(ch)
                    }
                    space = false;
                }
                if space && !out.is_empty() && !out.ends_with([' ', '\t', '\n']) {
                    out.push(' ')
                }
            }
        }
        if block {
            while out.ends_with(' ') {
                out.pop();
            }
            if !out.ends_with('\n') || tag == "p" && out.len() == start && !out.ends_with("\n\n") {
                out.push('\n')
            }
        }
    }
    if el
        .ancestors()
        .filter_map(ElementRef::wrap)
        .enumerate()
        .any(|(depth, p)| {
            depth > MAX_NESTING || hidden(p) || (exclude_submissions && submission_area(p))
        })
    {
        return String::new();
    }
    let mut out = String::new();
    visit(el, exclude_submissions, &mut out, 0);
    display(out.trim())
}
fn attr<'a>(el: ElementRef<'a>, css: &'static str) -> Option<&'a str> {
    first(el, css)?.attr("href")
}
/// Return the first decimal identifier for the given keys, at most 20 digits.
pub fn number(url: &Url, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some((_, v)) = url.query_pairs().find(|(k, _)| *k == *key)
            && (1..=20).contains(&v.len())
            && v.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(v.into_owned());
        }
    }
    None
}
/// Archive-compatible attachment identity excluding rotating query parameters.
pub fn link_id(url: &Url) -> String {
    // Never key a persisted record on a rotating token or signed query.
    let mut key = url.path().to_owned();
    for k in [
        "id",
        "bwid",
        "articleid",
        "boardid",
        "fileid",
        "itemid",
        "attachmentid",
        "idx",
        "no",
    ] {
        if let Some(id) = number(url, &[k]) {
            key.push_str(&format!(":{k}:{id}"))
        }
    }
    digest(key)[..16].to_owned()
}
pub fn dashboard(html: &str) -> Result<Vec<Course>> {
    let base = Url::parse(HOME).unwrap();
    let doc = Html::parse_document(html);
    let mut seen = HashSet::new();
    let mut courses = Vec::new();
    for item in doc.select(&selector(".course-box")) {
        let Some(href) = attr(item, "a.course-link") else {
            continue;
        };
        let Ok(url) = join(&base, href) else { continue };
        if url.path() != "/course/view.php" {
            continue;
        }
        let Some(id) = number(&url, &["id"]) else {
            continue;
        };
        let url = base
            .join(&format!("/course/view.php?id={id}"))
            .map_err(|_| Fault::Parse)?;
        if !seen.insert(id.clone()) {
            continue;
        }
        let name = title(item, ".course-title h3")
            .or_else(|| title(item, ".course-title"))
            .unwrap_or_else(|| format!("강의 {id}"));
        check_label(&name)?;
        if courses.len() >= MAX_COURSES {
            return Err(Fault::Limit);
        }
        courses.push(Course {
            id,
            semester: terms::dashboard_term(item, &name),
            name,
            url,
        });
    }
    if courses.is_empty()
        && doc
            .select(&selector("a.btn-sso, input[type=password]"))
            .next()
            .is_some()
    {
        return Err(Fault::Auth);
    }
    if courses.is_empty()
        && doc
            .select(&selector(
                "a[href*='logout.php'], a[href*='/local/ubion/user/index.php']",
            ))
            .next()
            .is_none()
    {
        return Err(Fault::Parse);
    }
    Ok(courses)
}
pub fn class_page(course: &Course, html: &str) -> Result<(Vec<Activity>, Vec<BoardLink>)> {
    check_label(&course.name)?;
    let doc = Html::parse_document(html);
    let mut items: Vec<Activity> = Vec::new();
    let mut seen = std::collections::HashMap::<_, usize>::new();
    let topics = doc
        .select(&selector(".format-topics, [data-format='topics']"))
        .next()
        .is_some();
    // A current-week shortcut may appear before the chronological list.
    // Prefer the original section, then fill in shortcut-only activities.
    let mut sections = doc
        .select(&selector("li.section"))
        .take(MAX_PLAN + 1)
        .enumerate()
        .collect::<Vec<_>>();
    if sections.len() > MAX_PLAN {
        return Err(Fault::Limit);
    }
    sections.sort_by_key(|(_, week)| {
        let name = title(*week, ".sectionname")
            .unwrap_or_default()
            .to_lowercase()
            .replace(' ', "");
        matches!(
            name.as_str(),
            "이번주강의" | "이번주" | "thisweek" | "currentweek"
        )
    });
    for (section, week) in sections {
        let label = title(week, ".sectionname")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "주차 미지정".into());
        check_label(&label)?;
        let period = title(week, ".section-period, .sectiondate, .section-date")
            .map(|v| v.chars().take(100).collect::<String>())
            .unwrap_or_default();
        for (position, item) in week.select(&selector("li.activity")).enumerate() {
            let classes = item.value().classes().collect::<Vec<_>>();
            let (kind, module) = if classes.contains(&"modtype_ubfile") {
                (Kind::File, "ubfile")
            } else if classes.contains(&"modtype_resource") {
                (Kind::File, "resource")
            } else if classes.contains(&"modtype_assign") {
                (Kind::Assignment, "assign")
            } else if classes.contains(&"modtype_vod") {
                (Kind::Video, "vod")
            } else {
                continue;
            };
            let Some(link) = first(item, ".activityinstance a[href]") else {
                continue;
            };
            let href = link.attr("href").unwrap_or_default();
            let Ok(url) = join(&course.url, href) else {
                continue;
            };
            if url.path() != format!("/mod/{module}/view.php") {
                continue;
            }
            let Some(id) = number(&url, &["id"]) else {
                continue;
            };
            let identity = (kind, id.clone());
            if let Some(&offset) = seen.get(&identity) {
                items[offset].restricted |= blocked(link);
                continue;
            }
            seen.insert(identity, items.len());
            let name = title(item, ".instancename")
                .or_else(|| title(item, ".activityinstance a"))
                .unwrap_or_else(|| format!("자료 {id}"));
            check_label(&name)?;
            if items.len() >= MAX_PLAN {
                return Err(Fault::Limit);
            }
            let summary = if matches!(kind, Kind::File | Kind::Video) {
                first(
                    item,
                    ".activity-description, .contentafterlink, .activity-desc",
                )
                .map(|el| visible_text(el, true).chars().take(256).collect())
                .unwrap_or_default()
            } else {
                String::new()
            };
            let lesson = Lesson {
                title: name.clone(),
                summary,
                period: period.clone(),
                topics,
            };
            items.push(Activity {
                restricted: blocked(link),
                meta: Description {
                    lesson: lesson.valid().then_some(lesson),
                    post_number: None,
                    course_id: course.id.clone(),
                    course: course.name.clone(),
                    name,
                    week: label.clone(),
                    sequence: Some([section as u32, position as u32]),
                    id,
                    kind,
                },
                url,
            });
        }
    }
    let mut boards = Vec::new();
    let mut board_ids = HashSet::new();
    for link in doc.select(&selector("a[href*='ubboard/view.php']")) {
        if blocked(link) {
            continue;
        }
        let name = title(link, ".instancename")
            .unwrap_or_else(|| text(link))
            .to_lowercase()
            .replace(' ', "");
        let label = if name.starts_with("질의응답")
            || name.starts_with("q&a")
            || name.starts_with("qna")
            || name.starts_with("questionsandanswers")
        {
            "질의응답"
        } else if name.starts_with("자료실")
            || name.starts_with("resources")
            || name.starts_with("materials")
        {
            "자료실"
        } else if name.contains("공지")
            || name.starts_with("notice")
            || name.starts_with("announcement")
            || link.value().classes().any(|v| v == "btn-more")
                && link
                    .ancestors()
                    .filter_map(ElementRef::wrap)
                    .any(|n| n.value().classes().any(|c| c == "course-article-header"))
        {
            "Announcements"
        } else {
            continue;
        };
        let Ok(url) = join(&course.url, link.attr("href").unwrap_or_default()) else {
            continue;
        };
        if url.path() != "/mod/ubboard/view.php" {
            continue;
        }
        let Some(id) = number(&url, &["id"]) else {
            continue;
        };
        if board_ids.insert(id) {
            if boards.len() >= 500 {
                return Err(Fault::Limit);
            }
            boards.push(BoardLink { label, url })
        }
    }
    if items.is_empty() && boards.is_empty() && doc.select(&selector("li.section")).next().is_none()
    {
        return Err(Fault::Parse);
    }
    Ok((items, boards))
}

pub fn announcements(course: &Course, board: &Url, html: &str) -> Result<(Vec<Activity>, usize)> {
    check_label(&course.name)?;
    let doc = Html::parse_document(html);
    let mut items = Vec::new();
    for el in doc.select(&selector(
        "table.ubboard_table tbody tr td:nth-child(2) a, ul.article-list li.article-list-item a",
    )) {
        let Some(href) = el.attr("href") else {
            continue;
        };
        let Ok(url) = join(board, href) else { continue };
        if url.path() != "/mod/ubboard/article.php"
            || number(&url, &["id"]) != number(board, &["id"])
        {
            continue;
        }
        let name = title(el, ".article-subject").unwrap_or_else(|| text(el));
        check_label(&name)?;
        if items.len() >= MAX_PLAN {
            return Err(Fault::Limit);
        }
        let id = number(&url, &["bwid", "articleid", "idx", "no"]).unwrap_or_else(|| link_id(&url));
        let post_number = el
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|p| p.value().name() == "tr")
            .and_then(|row| title(row, "td:first-child"))
            .filter(|s| !s.is_empty() && s.len() <= 12 && s.bytes().all(|c| c.is_ascii_digit()));
        items.push(Activity {
            restricted: blocked(el),
            meta: Description {
                lesson: None,
                post_number,
                course_id: course.id.clone(),
                course: course.name.clone(),
                name,
                week: "Announcements".into(),
                sequence: None,
                id,
                kind: Kind::Notice,
            },
            url,
        })
    }
    if items.is_empty() {
        let empty = doc
            .select(&selector("table.ubboard_table tbody, ul.article-list"))
            .any(|list| {
                let label = text(list).replace(' ', "").to_lowercase();
                label.contains("등록된게시글이없습니다")
                    || label.contains("등록된글이없습니다")
                    || label.contains("noposts")
            });
        if !empty {
            return Err(Fault::Parse);
        }
    }
    let pages = doc
        .select(&selector("ul.pagination .page-link"))
        .filter_map(|a| text(a).parse::<usize>().ok())
        .max()
        .unwrap_or(1);
    if pages > 500 {
        return Err(Fault::Limit);
    }
    Ok((items, pages))
}

/// Parse one selected assignment or article. Submission links require explicit consent.
pub fn detail(
    activity: &Activity,
    html: &str,
    instructors: bool,
    submissions: bool,
) -> Result<Detail> {
    if activity.restricted {
        return Err(Fault::Restricted);
    }
    let doc = Html::parse_document(html);
    let root = doc.root_element();
    let mut attachments = Vec::<Attachment>::new();
    let mut omitted_links = 0;
    let mut seen = std::collections::HashMap::<String, usize>::new();
    let mut rejected = HashSet::new();
    let mut collect = |scope: ElementRef<'_>, css: &'static str, kind| -> Result<()> {
        for a in scope.select(&selector(css)) {
            let Some(href) = a.attr("href") else { continue };
            if kind != AttachmentKind::Submission
                && (submission_area(a)
                    || a.ancestors()
                        .filter_map(ElementRef::wrap)
                        .any(submission_area))
            {
                continue;
            }
            let Ok(mut url) = join(&activity.url, href) else {
                omitted_links += 1;
                continue;
            };
            let path = url.path();
            if !(path.starts_with("/pluginfile.php/")
                || path == "/pluginfile.php"
                || (kind == AttachmentKind::Notice
                    && path.starts_with("/mod/ubboard/")
                    && path.ends_with("download.php")))
            {
                omitted_links += 1;
                continue;
            }
            url.set_fragment(None);
            // A stable ID can identify only one URL and one authorization
            // scope. A blocked alias also revokes a previously seen link.
            let id = link_id(&url);
            if blocked(a) || rejected.contains(&id) {
                if rejected.insert(id) && rejected.len() > MAX_ATTACHMENTS {
                    return Err(Fault::Limit);
                }
                omitted_links += 1;
                continue;
            }
            if let Some(&index) = seen.get(&id) {
                let prior = &attachments[index];
                if prior.url != url || prior.kind != kind {
                    rejected.insert(id);
                    omitted_links += 1;
                }
                continue;
            }
            let name = text(a);
            check_label(&name)?;
            if attachments.len() >= MAX_ATTACHMENTS {
                return Err(Fault::Limit);
            }
            seen.insert(id.clone(), attachments.len());
            attachments.push(Attachment {
                id,
                name,
                url,
                kind,
            });
        }
        Ok(())
    };
    let (heading, body, date) = match activity.meta.kind {
        Kind::Assignment => {
            let main = first(root, "div#intro").or_else(|| first(root, "div.generalbox"));
            if main.is_none()
                && first(root, ".submissionstatustable, .fileuploadsubmission").is_none()
            {
                return Err(Fault::Parse);
            }
            if instructors && let Some(el) = main {
                collect(el, "a[href*='pluginfile.php']", AttachmentKind::Instructor)?;
            }
            if submissions {
                let scope = if first(root, ".fileuploadsubmission").is_some() {
                    ".fileuploadsubmission a[href*='pluginfile.php']"
                } else {
                    ".submissionstatustable a[href*='pluginfile.php']"
                };
                collect(root, scope, AttachmentKind::Submission)?;
            }
            (
                first(root, "h2")
                    .map(|el| visible_text(el, true))
                    .filter(|s| !s.is_empty()),
                main.map(|el| body_text(el, true)).unwrap_or_default(),
                String::new(),
            )
        }
        Kind::Notice | Kind::Post => {
            let container = first(root, ".ubboard_view").ok_or(Fault::Parse)?;
            let date = container
                .select(&selector(".info"))
                .map(text)
                .find(|s| s.contains("작성일"))
                .unwrap_or_default();
            if instructors {
                collect(container, "ul.files li a", AttachmentKind::Notice)?;
            }
            (
                title(container, ".subject"),
                first(container, ".text_to_html")
                    .map(|el| body_text(el, false))
                    .unwrap_or_default(),
                date,
            )
        }
        _ => return Err(Fault::Unsupported),
    };
    if !rejected.is_empty() {
        let before = attachments.len();
        attachments.retain(|link| !rejected.contains(&link.id));
        omitted_links += before - attachments.len();
    }
    let deadline = if activity.meta.kind == Kind::Assignment {
        root.select(&selector(".submissionstatustable tr, .assignmentdates tr"))
            .find_map(|row| {
                let label = title(row, "th, td:first-child")?
                    .to_lowercase()
                    .replace([' ', ':', '：'], "");
                if !matches!(
                    label.as_str(),
                    "종료일시"
                        | "제출마감"
                        | "제출마감일"
                        | "마감일"
                        | "마감일시"
                        | "duedate"
                        | "마감기한"
                ) {
                    return None;
                }
                let value = title(row, "td:last-child")?;
                if value.len() > 128
                    || value.contains("://")
                    || !value.chars().any(|c| c.is_ascii_digit())
                {
                    return None;
                }
                Some(value)
            })
    } else {
        None
    };
    let submission_status = if submissions && activity.meta.kind == Kind::Assignment {
        root.select(&selector(".submissionstatustable tr"))
            .find_map(|row| {
                let label = title(row, "th, td:first-child")?
                    .to_lowercase()
                    .replace([' ', ':', '：'], "");
                if !matches!(label.as_str(), "제출여부" | "제출상태" | "submissionstatus") {
                    return None;
                }
                let value = title(row, "td:last-child")?;
                (value.len() <= 128 && !value.contains("://") && value != "-").then_some(value)
            })
    } else {
        None
    };
    if body.trim().is_empty() && attachments.is_empty() {
        if omitted_links > 0 {
            return Err(Fault::Restricted);
        }
        // A real deadline is useful for assignments with no instructions or
        // files. Do not accept login pages or unrelated empty boxes.
        if deadline.is_none() && submission_status.is_none() {
            return Err(Fault::Empty);
        }
    }
    Ok(Detail {
        deadline,
        submission_status,
        title: heading.unwrap_or_else(|| activity.meta.name.clone()),
        body,
        date,
        attachments,
        omitted_links,
    })
}

// Some file modules respond with a landing page. Only a single, explicit
// resource link qualifies. Embedded viewers and unrelated course files do not.
/// Resolve a single explicit resource link while rejecting restricted landing pages.
pub fn resource_download(base: &Url, html: &str) -> Result<Url> {
    if !matches!(
        base.path(),
        "/mod/resource/view.php" | "/mod/ubfile/view.php"
    ) {
        return Err(Fault::Unsupported);
    }
    let doc = Html::parse_document(html);
    if doc.select(&selector("[data-download='false' i], [data-drm], [data-region='access-restricted'], .errorbox, [controlslist~='nodownload' i]")).next().is_some(){
        return Err(Fault::Restricted);
    }
    let links = selector(
        ".resourceworkaround a[href],a[download][href],a.btn-download[href],a[data-action='download'][href]",
    );
    let mut result = None;
    for link in doc.select(&links) {
        let Some(href) = link.attr("href") else {
            continue;
        };
        if submission_url(href)
            || link
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(submission_area)
        {
            continue;
        }
        let Ok(mut url) = join(base, href) else {
            continue;
        };
        url.set_fragment(None);
        let path = url.path();
        let resource = |p: &str| p.contains("/mod_resource/") || p.contains("/mod_ubfile/");
        let allowed_file = path.starts_with("/pluginfile.php/") && resource(path)
            || path == "/pluginfile.php"
                && url
                    .query_pairs()
                    .any(|(key, value)| key == "file" && resource(&value))
            || path == "/mod/ubfile/download.php" && base.path() == "/mod/ubfile/view.php";
        if !allowed_file {
            continue;
        }
        if blocked(link) {
            return Err(Fault::Restricted);
        }
        if result.as_ref().is_some_and(|prior| prior != &url) {
            return Err(Fault::Unsupported);
        }
        result = Some(url);
    }
    result.ok_or(Fault::Unsupported)
}

// Prefer an explicit download over an HLS player. The player resolver is
// scoped to selected VOD activities, not arbitrary pages in the library.
/// Resolve only an explicit video download link from a selected Archive activity.
#[cfg(any(feature = "archive", test))]
pub fn video_download(base: &Url, html: &str) -> Result<Url> {
    explicit_video_link(base, &Html::parse_document(html))
}
/// Inspect a parsed document for an explicit, visible Archive video download link.
#[cfg(any(feature = "archive", test))]
pub fn explicit_video_link(base: &Url, doc: &Html) -> Result<Url> {
    doc.select(&selector(
        "a[download][href], a.btn-download[href], a[data-action='download'][href]",
    ))
    .filter(|a| {
        !blocked(*a)
            && !submission_area(*a)
            && !a
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(submission_area)
    })
    .filter_map(|a| join(base, a.attr("href")?).ok())
    .find(|u| {
        let path = u.path().to_lowercase();
        path.ends_with(".mp4")
            || path.ends_with(".mov")
            || path.ends_with(".m3u8")
            || path.ends_with(".webm")
            || path.ends_with("/download.php")
            || path.contains("/pluginfile.php/")
    })
    .ok_or(Fault::Restricted)
}

pub(crate) fn check_page(body: &str, article: bool) -> Result<()> {
    if body.contains("btn-sso")
        || body
            .as_bytes()
            .windows(8)
            .any(|v| v.eq_ignore_ascii_case(b"password"))
    {
        let doc = Html::parse_document(body);
        let root = doc.root_element();
        // Board articles can include an unrelated password field. Only the
        // normal, already-visible article body is eligible for archiving.
        if first(
            root,
            ".btn-sso, form[action*='/login/'] input[type=password]",
        )
        .is_some()
        {
            return Err(Fault::Auth);
        }
        if first(root, "input[type=password]").is_some() {
            if !article {
                return Err(Fault::Auth);
            }
            if first(root, ".ubboard_view .text_to_html").is_none() {
                return Err(Fault::Forbidden);
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;
