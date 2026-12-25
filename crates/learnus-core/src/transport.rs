//! Bounded blocking transport. Each session owns its own cookie scope.
use crate::{
    Control, Fault, HOME, HOST, HTML_LIMIT, RequestPolicy, Result, limits::Gate, model::*,
    parser::*, policy::backoff,
};
use reqwest::{
    Method, Url,
    blocking::{Client, Response},
    header,
    redirect::Policy,
};
use std::{collections::HashMap, io::Read, sync::Arc, time::Duration};

// Enforce the same request semantics if a downstream dependency also enables
// transparent decompression or another transport feature on reqwest.
fn network_client(timeout: Duration) -> reqwest::blocking::ClientBuilder {
    Client::builder()
        .redirect(Policy::none())
        .retry(reqwest::retry::never())
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("LearnUsSDK/", env!("CARGO_PKG_VERSION")))
        .timeout(timeout)
}
// Blocking clients are created and used only by worker threads. The LearnUs
// client and Google's credentialed client never share cookies or redirects.
/// Low-level Archive session. Clones share cookies, rate limits and connection pools.
#[derive(Clone)]
pub struct Session {
    legacy: bool,
    backend: Arc<dyn Backend>,
    pub(crate) policy: RequestPolicy,
    gate: Gate,

    #[cfg(any(test, feature = "loopback-tests"))]
    pub(crate) test_origin: Option<Url>,
}
/// Create a fresh, empty in-memory cookie jar for one account.
#[cfg(any(test, feature = "archive"))]
pub fn jar() -> Arc<reqwest::cookie::Jar> {
    Arc::new(reqwest::cookie::Jar::default())
}
impl Session {
    fn legacy_target(&self, url: &Url) -> bool {
        #[cfg(feature = "loopback-tests")]
        if self.test_origin.is_some() && self.legacy {
            return true;
        }
        self.legacy
            && [".mp4", ".mov", ".webm"]
                .iter()
                .any(|ext| url.path().to_ascii_lowercase().ends_with(ext))
    }
    /// Construct the Archive adapter. Calls must run on a blocking worker.
    #[cfg(any(test, feature = "archive"))]
    pub fn new(store: Arc<reqwest::cookie::Jar>) -> Result<Self> {
        let mut session = Self::connect(
            store,
            RequestPolicy {
                max_pages: 500,
                ..Default::default()
            },
        )?;
        session.legacy = true;
        Ok(session)
    }
    pub(crate) fn connect(store: Arc<reqwest::cookie::Jar>, policy: RequestPolicy) -> Result<Self> {
        let policy = policy.validate()?;
        let client = network_client(policy.timeout)
            .cookie_provider(store)
            .build()?;
        Ok(Self {
            backend: Arc::new(Network {
                client,
                media_client: std::sync::OnceLock::new(),
            }),
            policy,
            legacy: false,
            gate: Gate::default(),

            #[cfg(any(test, feature = "loopback-tests"))]
            test_origin: None,
        })
    }
    pub(crate) fn synthetic(policy: RequestPolicy) -> Result<Self> {
        Ok(Self {
            backend: Arc::new(Synthetic),
            policy: policy.validate()?,
            legacy: false,
            gate: Gate::default(),

            #[cfg(any(test, feature = "loopback-tests"))]
            test_origin: None,
        })
    }
    /// Built-in synthetic pages for Archive contract tests.
    #[cfg(feature = "loopback-tests")]
    pub fn fixture() -> Result<Self> {
        Self::synthetic(RequestPolicy::default())
    }
    pub(crate) fn replay(policy: RequestPolicy, raw: &[u8]) -> Result<Self> {
        let mut s = Self::synthetic(policy)?;
        s.backend = Arc::new(Replay::parse(raw)?);
        Ok(s)
    }
    /// Redirect synthetic tests to a loopback port. Never attach a real session.
    #[cfg(feature = "loopback-tests")]
    pub fn set_loopback(&mut self, origin: Url) -> Result<()> {
        if origin.host_str() != Some("127.0.0.1")
            || origin.scheme() != "http"
            || origin.port().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
        {
            return Err(Fault::Restricted);
        }

        self.test_origin = Some(origin);
        self.policy.min_interval = Duration::ZERO;
        self.policy.concurrency = 32;
        Ok(())
    }
    pub(crate) fn head(&self, url: &Url, ctrl: &Control) -> Result<Response> {
        self.request(Method::HEAD, url, ctrl, None, false)
            .map(|(r, _)| r)
    }
    /// Read an approved Archive route with an optional conditional ETag.
    pub fn get(
        &self,
        initial: &Url,
        control: &Control,
        validator: Option<&str>,
    ) -> Result<Response> {
        self.request(Method::GET, initial, control, validator, false)
            .map(|(res, _)| res)
    }

    /// Retrieve a selected Archive media response with an isolated client for the CDN.
    #[cfg(feature = "archive")]
    pub fn video_get(&self, url: &Url, control: &Control) -> Result<(Response, Url)> {
        self.request(Method::GET, url, control, None, true)
    }

    // A failed HEAD is not proof that a normal download is unavailable. Never
    // fall back to reading file contents just to obtain their size.
    /// Probe Archive file length using HEAD with no request-body fallback.
    #[cfg(feature = "archive")]
    pub fn known_size(&self, url: &Url, control: &Control) -> Result<Option<u64>> {
        let response = match self.request(Method::HEAD, url, control, None, false) {
            Ok((response, _)) => response,
            Err(Fault::Unsupported | Fault::Forbidden | Fault::Missing) => return Ok(None),
            Err(e) => return Err(e),
        };
        let mime = content_type(&response);
        if matches!(
            mime.as_str(),
            "text/html"
                | "application/xhtml+xml"
                | "application/json"
                | "application/vnd.apple.mpegurl"
                | "application/x-mpegurl"
        ) || response
            .headers()
            .get(header::CONTENT_ENCODING)
            .is_some_and(|s| s != "identity")
            || response.headers().contains_key(header::TRANSFER_ENCODING)
            || response
                .url()
                .path()
                .to_ascii_lowercase()
                .ends_with(".m3u8")
        {
            return Ok(None);
        }
        // reqwest's response body length for HEAD is always zero.
        Ok(response
            .headers()
            .get(header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&v| v > 0 && v < 1 << 53))
    }

    fn request(
        &self,
        method: Method,
        initial: &Url,
        control: &Control,
        validator: Option<&str>,
        media: bool,
    ) -> Result<(Response, Url)> {
        control.check()?;
        self.backend.send(
            self,
            Request {
                method,
                initial,
                control,
                validator,
                media,
                probe: false,
            },
        )
    }
    pub(crate) fn check_session(&self, control: &Control) -> Result<()> {
        control.check()?;
        let (res, _) = self.backend.send(
            self,
            Request {
                method: Method::GET,
                initial: &Url::parse(HOME).unwrap(),
                control,
                validator: None,
                media: false,
                probe: true,
            },
        )?;
        dashboard(&page_text(res, control)?)?;
        Ok(())
    }
    /// Read a bounded HTML page and detect authentication challenges.
    pub fn html(&self, url: &Url, control: &Control) -> Result<String> {
        let response = self.get(url, control, None)?;
        page_text(response, control)
    }
    /// Read current dashboard enrollments without historical discovery.
    pub fn home_courses(&self, control: &Control) -> Result<Vec<Course>> {
        dashboard(&self.html(&Url::parse(HOME).unwrap(), control)?)
    }
    /// Read the classroom and paginate its supported boards with a shared budget.
    pub fn plan(&self, c: &Course, control: &Control) -> Result<CoursePlan> {
        let (items, boards) = class_page(c, &self.html(&c.url, control)?)?;
        let mut result = CoursePlan {
            items,
            ..Default::default()
        };
        let mut remaining = self.policy.max_pages;
        // Notice IDs intentionally omit the module to preserve existing
        // journal keys. Never let another board overwrite a prior denial.
        let mut seen = HashMap::<_, usize>::new();
        'board: for BoardLink { label, url } in boards {
            let start = result.items.len();
            let mut page = 1;
            let mut count = 1;
            while page <= count {
                if remaining == 0 {
                    result.warning.get_or_insert(Fault::Limit);
                    break 'board;
                }
                remaining -= 1;
                let mut current = url.clone();
                if page > 1 {
                    let rest = url
                        .query_pairs()
                        .filter(|(k, _)| k != "page")
                        .collect::<Vec<_>>();
                    current
                        .query_pairs_mut()
                        .clear()
                        .extend_pairs(rest)
                        .append_pair("page", &page.to_string());
                }
                let (posts, max) = match self
                    .html(&current, control)
                    .and_then(|s| announcements(c, &url, &s))
                {
                    Ok(page) => page,
                    Err(e) if e.terminal() => return Err(e),
                    Err(e) => {
                        result.warning.get_or_insert(e);
                        if e == Fault::Busy {
                            break 'board;
                        }
                        continue 'board;
                    }
                };
                count = count.max(max);
                for mut post in posts {
                    if label != "Announcements" {
                        post.meta.kind = Kind::Post;
                        post.meta.week = label.into();
                        post.meta.id = format!(
                            "{}-{}",
                            number(&url, &["id"]).ok_or(Fault::Parse)?,
                            post.meta.id
                        );
                    }
                    let key = post.meta.key();
                    if let Some(&i) = seen.get(&key) {
                        if i < start {
                            result.items[i].restricted = true;
                            result.warning.get_or_insert(Fault::Partial);
                        } else {
                            result.items[i].restricted |= post.restricted;
                        }
                    } else {
                        if result.items.len() >= crate::limits::MAX_PLAN {
                            result.warning.get_or_insert(Fault::Limit);
                            break 'board;
                        }
                        seen.insert(key, result.items.len());
                        result.items.push(post)
                    }
                }
                page += 1;
            }
            result.boards.push(BoardCount {
                course_id: c.id.clone(),
                label,
                count: result.items.len() - start,
            });
        }
        Ok(result)
    }
}
struct Request<'a> {
    method: Method,
    initial: &'a Url,
    control: &'a Control,
    validator: Option<&'a str>,
    media: bool,
    probe: bool,
}

// Only internal implementations can construct or dispatch requests.
// A fixture session has no HTTP client, jar or fallback to a socket.
trait Backend: Send + Sync {
    fn send(&self, session: &Session, request: Request<'_>) -> Result<(Response, Url)>;
}
mod replay;
use replay::Replay;
struct Synthetic;
impl Backend for Synthetic {
    fn send(&self, _: &Session, r: Request<'_>) -> Result<(Response, Url)> {
        allowed(r.initial)?;
        crate::routes::read_route(r.initial)?;
        crate::synthetic::response(&r.method, r.initial).map(|v| (v, r.initial.clone()))
    }
}
struct Network {
    client: Client,
    media_client: std::sync::OnceLock<Result<Client>>,
}
impl Backend for Network {
    fn send(&self, session: &Session, request: Request<'_>) -> Result<(Response, Url)> {
        let Request {
            method,
            initial,
            control,
            validator,
            media,
            probe,
        } = request;
        let retries = if probe {
            0
        } else {
            u32::from(session.policy.retries)
        };
        let mut url = initial.clone();
        let mut redirects = 0;
        let mut attempt = 0;
        loop {
            control.check()?;
            if media {
                media_allowed(&url)?;
            } else {
                allowed(&url)?;
                if !session.legacy_target(&url) {
                    crate::routes::read_route(&url)?;
                }
            }
            // A CDN never receives the school's cookie jar. Re-evaluate both
            // the destination and the client on every redirect.
            let client = if url.host_str() == Some(HOST) {
                &self.client
            } else {
                self.media_client
                    .get_or_init(|| {
                        network_client(session.policy.timeout)
                            .build()
                            .map_err(Fault::from)
                    })
                    .as_ref()
                    .map_err(|e| *e)?
            };
            let target = url.clone();
            #[cfg(any(test, feature = "loopback-tests"))]
            let target = match &session.test_origin {
                Some(origin) => {
                    let mut out = origin.clone();
                    out.set_path(url.path());
                    out.set_query(url.query());
                    out
                }
                None => target,
            };
            let permit = session.gate.acquire(&session.policy, control)?;
            let mut req = client
                .request(method.clone(), target)
                .header(header::ACCEPT_ENCODING, "identity");
            if method == Method::HEAD {
                req = req.timeout(session.policy.timeout.min(Duration::from_secs(12)));
            }
            if let Some(etag) = validator {
                req = req.header(header::IF_NONE_MATCH, etag)
            }
            let response = req.send();
            control.check()?;
            let mut res = match response {
                Err(_) if method == Method::GET && attempt < retries => {
                    drop(permit);
                    control.wait(backoff(attempt, None))?;
                    attempt += 1;
                    continue;
                }
                other => other?,
            };
            res.extensions_mut().insert(permit);
            // Apply explicit denial before returning any successful response
            // (including HEAD and 304) or following any redirect. Archive also
            // consumes raw responses through this boundary.
            if (res.status().is_success() || res.status().is_redirection()) && denied(&res) {
                return Err(Fault::Restricted);
            }
            match res.status().as_u16() {
                200 => return Ok((res, url)),
                304 if validator.is_some() => return Ok((res, url)),
                301 | 302 | 303 | 307 | 308 if redirects < 6 => {
                    let location = res
                        .headers()
                        .get(header::LOCATION)
                        .and_then(|v| v.to_str().ok())
                        .ok_or(Fault::Restricted)?;
                    url = if media {
                        let next = media_join(&url, location)?;
                        if url.host_str() != Some(HOST) && next.host_str() == Some(HOST) {
                            return Err(Fault::Restricted);
                        }
                        next
                    } else {
                        let next = join(&url, location)?;
                        // Never upgrade an ordinary file request to a private submission.
                        if !submission_url(initial.as_str()) && submission_url(next.as_str()) {
                            return Err(Fault::Restricted);
                        }
                        next
                    };
                    if probe {
                        return Err(Fault::Restricted);
                    }
                    redirects += 1;
                }
                301..=308 => return Err(Fault::Restricted),
                401 => return Err(Fault::Auth),
                403 => return Err(Fault::Forbidden),
                404 | 410 => return Err(Fault::Missing),
                501 if method == Method::HEAD => return Err(Fault::Unsupported),
                status @ (408 | 429 | 500..=599) => {
                    let hint = res
                        .headers()
                        .get(header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok());
                    let hint_present = hint.is_some();
                    let delay = backoff(attempt, hint);
                    drop(res);
                    if status == 429 || hint_present {
                        session.gate.defer(delay)?;
                    }
                    if delay > Duration::from_secs(120) {
                        return Err(Fault::Busy);
                    }
                    if attempt >= retries || method != Method::GET {
                        return Err(match status {
                            429 => Fault::Busy,
                            408 => Fault::Timeout,
                            _ => Fault::Network,
                        });
                    }
                    control.wait(delay)?;
                    attempt += 1;
                }

                _ => return Err(Fault::Unsupported),
            }
        }
    }
}
fn denied(response: &Response) -> bool {
    response
        .headers()
        .get_all("x-download-allowed")
        .iter()
        .any(|v| v != "true")
}
/// Decode a bounded UTF-8 body and detect login pages and protected articles.
pub fn page_text(mut res: Response, control: &Control) -> Result<String> {
    control.check()?;
    let article = res.url().path() == "/mod/ubboard/article.php";
    let mut bytes = Vec::new();
    if res.content_length().is_some_and(|n| n > HTML_LIMIT) {
        return Err(Fault::Limit);
    }
    let mut chunk = [0; 16384];
    loop {
        control.check()?;
        let read = res.read(&mut chunk);
        control.check()?;
        let n = read.map_err(Fault::read_error)?;
        if n == 0 {
            break;
        }
        if (bytes.len() + n) as u64 > HTML_LIMIT {
            return Err(Fault::Limit);
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
    control.check()?;
    let body = String::from_utf8(bytes).map_err(|_| Fault::Parse)?;
    check_page(&body, article)?;
    Ok(body)
}

/// Check the Archive allowlist for selected media endpoints.
pub fn media_allowed(url: &Url) -> Result<()> {
    if !host_safe(url) {
        return Err(Fault::Restricted);
    }
    match url.host_str() {
        Some(HOST | "infra.yonsei.ac.kr") => {
            allowed(url)?;
            let path = url.path().to_ascii_lowercase();
            if submission_url(url.as_str())
                || !([
                    ".mp4", ".mov", ".webm", ".m3u8", ".ts", ".m4s", ".m4a", ".aac",
                ]
                .iter()
                .any(|ext| path.ends_with(ext))
                    || path.starts_with("/pluginfile.php/")
                    || path == "/mod/vod/download.php")
            {
                return Err(Fault::Restricted);
            }
            Ok(())
        }
        #[cfg(any(test, feature = "loopback-tests"))]
        Some("media.example.invalid") => Ok(()),
        // The selected LearnUs player names this exact Naver CDN endpoint.
        // Never extend this to other customers of the same CDN.
        Some("tqozw4vr7987.edge.naverncp.com") if url.path().starts_with("/hls/") => Ok(()),
        _ => Err(Fault::Restricted),
    }
}

/// Resolve an Archive media reference and revalidate its origin.
pub fn media_join(base: &Url, value: &str) -> Result<Url> {
    let value = value.trim();
    if value.is_empty() || value.contains(['\\', '\r', '\n', '\0']) {
        return Err(Fault::Restricted);
    }
    let mut url = base.join(value).map_err(|_| Fault::Restricted)?;
    url.set_fragment(None);
    media_allowed(&url)?;
    if base.host_str() != Some(HOST) && base.host_str() != url.host_str() {
        return Err(Fault::Restricted);
    }
    Ok(url)
}

/// Return the lowercase media type without parameters or an empty string.
pub fn content_type(r: &Response) -> String {
    r.headers()
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}
#[cfg(test)]
mod tests;
