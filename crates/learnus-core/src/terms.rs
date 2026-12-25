//! LearnUs "과거강좌조회" exposes the entire enrolment table via the two
//! "전체" options. Read that table once, then visit only selected classrooms.
use crate::{
    Control, Fault, HOME, Result,
    limits::{MAX_COURSES, MAX_LABEL_BYTES},
    model::Course,
    parser::{first, join, number, selector, text},
    transport::Session,
};
use reqwest::Url;
use scraper::{ElementRef, Html};
use std::collections::{HashMap, HashSet};

const HISTORY: &str = "local/ubion/user/index.php?year=all&semester=all";
const EXTRA: &str = "비교과";
const OTHER: &str = "기타";

fn year(value: &str) -> bool {
    value.len() == 4 && value.starts_with("20") && value.bytes().all(|b| b.is_ascii_digit())
}

// The only values allowed to become a directory component for new backups.
// A calendar year must come from the school, never the computer's clock.
/// Sort key for canonical terms. Higher values are newer. Unknown terms rank zero.
pub fn rank(term: &str) -> u32 {
    match term {
        EXTRA => 2,
        OTHER => 1,
        _ => {
            let Some((y, period)) = term.split_once('-') else {
                return 0;
            };
            if !year(y) {
                return 0;
            }
            let order = match period {
                "1" => 1,
                "Summer" => 2,
                "2" => 3,
                "Winter" => 4,
                _ => return 0,
            };
            y.parse::<u32>().unwrap_or_default() * 10 + order
        }
    }
}

/// Validate a calendar, extracurricular or uncategorized Archive semester label.
pub fn valid(term: &str) -> bool {
    rank(term) != 0
}

fn school_term(y: &str, label: &str) -> Option<String> {
    let y = y.trim_end_matches('년').trim();
    if !year(y) {
        return None;
    }
    let compact = label
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    let period = match compact.as_str() {
        "10" | "1학기" | "1stsemester" | "spring" => "1",
        "11" | "여름계절수업" | "여름계절학기" | "여름학기" | "summer" | "summersession" => {
            "Summer"
        }
        "20" | "2학기" | "2ndsemester" | "fall" => "2",
        "21" | "겨울계절수업" | "겨울계절학기" | "겨울학기" | "winter" | "wintersession" => {
            "Winter"
        }
        _ => return None,
    };
    Some(format!("{y}-{period}"))
}

pub(super) fn dashboard_term(item: ElementRef<'_>, name: &str) -> String {
    if item
        .select(&selector(".badge-course"))
        .any(|b| text(b) == EXTRA)
    {
        return EXTRA.into();
    }
    // Older dashboards prefix the name with YYYY_<school code>_.
    let mut parts = name.split('_');
    school_term(
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    )
    .unwrap_or_else(|| OTHER.into())
}

fn course_row(row: ElementRef<'_>, base: &Url) -> Option<Course> {
    let mut cells = row
        .child_elements()
        .filter(|cell| cell.value().name() == "td");
    let semester = school_term(&text(cells.next()?), &text(cells.next()?))?;
    let a = first(cells.next()?, "a[href*='course/view.php']")?;
    let url = join(base, a.attr("href")?).ok()?;
    if url.path() != "/course/view.php" {
        return None;
    }
    let id = number(&url, &["id"])?;
    let name = text(a);
    if name.is_empty() {
        return None;
    }
    // Keep only the school's course ID. No form fields, fragments or extra
    // link parameters are used to visit a classroom.
    let url = base.join(&format!("/course/view.php?id={id}")).ok()?;
    Some(Course {
        id,
        name,
        semester,
        url,
    })
}

fn merge(history: &str, home: &mut Vec<Course>) -> Result<()> {
    let doc = Html::parse_document(history);
    let table = first(doc.root_element(), "table.table-coursemos").ok_or(Fault::Parse)?;
    let base = Url::parse(HOME).unwrap();
    let mut known: HashMap<_, _> = home
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.clone(), i))
        .collect();
    let mut from_history = HashSet::new();
    let mut partial = false;
    let mut read = false;
    for row in table.select(&selector("tbody tr")) {
        let Some(course) = course_row(row, &base) else {
            let label = text(row);
            if label.contains("참여중인 강좌가 없습니다")
                || label.contains("참여 중인 강좌가 없습니다")
            {
                read = true;
            } else {
                partial = true;
            }
            continue;
        };
        read = true;
        if course.name.len() > MAX_LABEL_BYTES {
            return Err(Fault::Limit);
        }
        if !from_history.insert(course.id.clone()) {
            let existing = &mut home[known[&course.id]];
            if existing.semester != course.semester {
                existing.semester = OTHER.into();
                partial = true;
            }
            continue;
        }
        if let Some(&index) = known.get(&course.id) {
            home[index] = course;
        } else {
            if home.len() >= MAX_COURSES {
                return Err(Fault::Limit);
            }
            known.insert(course.id.clone(), home.len());
            home.push(course);
        }
    }
    if !read {
        return Err(Fault::Parse);
    }
    if partial {
        return Err(Fault::Partial);
    }
    Ok(())
}

impl Session {
    /// Merge all-term history, retaining usable dashboard results on recoverable errors.
    pub fn with_history(
        &self,
        mut home: Vec<Course>,
        control: &Control,
    ) -> Result<(Vec<Course>, Option<Fault>)> {
        let url = Url::parse(HOME).unwrap().join(HISTORY).unwrap();
        let result = self
            .html(&url, control)
            .and_then(|html| merge(&html, &mut home));
        control.check()?;
        let warning = match result {
            Err(e) if e.terminal() => return Err(e),
            Err(e) if home.is_empty() => return Err(e),
            Err(e) => Some(e),
            Ok(()) => None,
        };
        home.sort_by_cached_key(|c| std::cmp::Reverse(rank(&c.semester)));
        Ok((home, warning))
    }
}

#[cfg(test)]
mod tests;
