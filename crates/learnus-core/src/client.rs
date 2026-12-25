//! High-level, session-scoped, read-only operations.
use crate::{
    Control, Fault, RequestPolicy, Result, limits::*, model::*, parser, terms, transport::Session,
};
use reqwest::Url;
use serde::Serialize;
use std::{
    collections::HashMap,
    fmt,
    sync::{Arc, Mutex, MutexGuard},
};

/// Optional exact semester. History is merged before filtering.
#[derive(Clone, Debug, Default)]
pub struct CourseFilter {
    /// Exact term accepted by [crate::terms::valid]. None includes every term.
    pub semester: Option<String>,
}

/// Deduplicated dashboard and historical enrollments, newest term first.
#[derive(Serialize)]
pub struct CourseList {
    /// Courses matching the requested semester filter.
    pub courses: Vec<Course>,
    /// Recoverable history failure. Inspect even when the list is nonempty.
    pub warning: Option<Fault>,
}

/// Instructor and notice links are listed by default. Submissions always require opt-in.
#[derive(Clone, Copy, Debug)]
pub struct DetailOptions {
    /// Include instructor and board attachments. Defaults to true.
    pub attachments: bool,
    /// Request personal status and permitted submission references. Defaults to false.
    pub submissions: bool,
}
impl Default for DetailOptions {
    fn default() -> Self {
        Self {
            attachments: true,
            submissions: false,
        }
    }
}

/// A host authorization adapter must approve this exact resource. It is responsible
/// for checking the current user's ownership before approving a submission.
#[derive(Debug)]
pub struct StorageRequest<'a> {
    /// Stable activity key scoped to this client.
    pub activity: &'a str,
    /// Opaque attachment ID, or None for the course file itself.
    pub attachment: Option<&'a str>,
    /// Origin of the requested attachment when present.
    pub kind: Option<AttachmentKind>,
}
type Grant = Arc<dyn Fn(StorageRequest<'_>) -> bool + Send + Sync>;

/// A fresh, isolated jar supplied by a user-approved authentication adapter.
/// No default session, credential prompts or browser storage access.
pub struct ApprovedSession {
    store: Arc<reqwest::cookie::Jar>,
    grant: Grant,
}
impl ApprovedSession {
    /// By default all storage and submission references are denied.
    pub fn new(store: Arc<reqwest::cookie::Jar>) -> Self {
        Self {
            store,
            grant: Arc::new(|_| false),
        }
    }
    /// Install an application policy for individually authorized files.
    pub fn with_storage(
        mut self,
        policy: impl Fn(StorageRequest<'_>) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.grant = Arc::new(policy);
        self
    }
}

/// Choose exactly one source and set the shared request bounds.
#[derive(Default)]
pub struct ClientBuilder {
    session: Option<ApprovedSession>,
    policy: RequestPolicy,
}
impl ClientBuilder {
    /// Run custom synthetic page fixtures through the same parsers. No network,
    /// personal submissions or file storage are enabled by this adapter.
    pub fn replay(self, fixture: &[u8]) -> Result<LearnUsClient> {
        if self.session.is_some() {
            return Err(Fault::Invalid);
        }
        Ok(LearnUsClient::new(
            Session::replay(self.policy, fixture)?,
            Arc::new(|_| false),
        ))
    }
    /// Supply an isolated session from the host's approved login adapter.
    pub fn session(mut self, session: ApprovedSession) -> Self {
        self.session = Some(session);
        self
    }
    /// Replace the default policy. Invalid values fail when the client is constructed.
    pub fn request_policy(mut self, policy: RequestPolicy) -> Self {
        self.policy = policy;
        self
    }
    /// Does not make a request. Verification happens at discovery.
    pub fn build(self) -> Result<LearnUsClient> {
        let auth = self.session.ok_or(Fault::Auth)?;
        Ok(LearnUsClient::new(
            Session::connect(auth.store, self.policy)?,
            auth.grant,
        ))
    }
    /// Use only built-in synthetic responses. No network fallback.
    pub fn synthetic(self) -> Result<LearnUsClient> {
        if self.session.is_some() {
            return Err(Fault::Invalid);
        }
        Ok(LearnUsClient::new(
            Session::synthetic(self.policy)?,
            Arc::new(|_| true),
        ))
    }
}

struct CachedCourse {
    course: Course,
    room_request: u64,
}

struct CachedActivity {
    activity: Arc<Activity>,
    detail_request: u64,
    attachments: Vec<Attachment>,
}

#[derive(Default)]
struct Index {
    courses: HashMap<String, CachedCourse>,
    activities: HashMap<String, CachedActivity>,
    attachment_count: usize,
    generation: u64,
    verified: bool,
}

struct State {
    session: Session,
    grant: Grant,
    index: Index,
}

/// Blocking client. Share via Arc. A close or cancellation is terminal.
/// No user-supplied URL is accepted. Navigation references are scoped to one discovery.
pub struct LearnUsClient {
    state: Mutex<Option<State>>,
    control: Control,
}
impl fmt::Debug for LearnUsClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LearnUsClient(<redacted>)")
    }
}

impl LearnUsClient {
    /// Test-only HTTP adapter. Fixed loopback IP, fresh empty jar and synthetic
    /// storage grants. This constructor is absent from normal builds.
    #[cfg(feature = "loopback-tests")]
    pub fn loopback_fixture(port: u16) -> Result<Self> {
        if port == 0 {
            return Err(Fault::Invalid);
        }
        let mut session = Session::connect(crate::transport::jar(), RequestPolicy::default())?;
        let endpoint =
            Url::parse(&format!("http://127.0.0.1:{port}/")).map_err(|_| Fault::Invalid)?;
        session.set_loopback(endpoint)?;
        Ok(Self::new(session, Arc::new(|_| true)))
    }
    /// Begin a client configuration with no credentials and conservative request limits.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }
    /// Create the built-in example client. This never opens a socket.
    pub fn synthetic() -> Result<Self> {
        Self::builder().synthetic()
    }
    fn new(session: Session, grant: Grant) -> Self {
        Self {
            state: Mutex::new(Some(State {
                session,
                grant,
                index: Index::default(),
            })),
            control: Control::default(),
        }
    }

    /// Stop outstanding operations and forget in-memory session data. Idempotent.
    /// This is local logout and does not revoke a remote SSO session.
    pub fn close(&self) {
        self.control.cancel();
        let old = self.state.lock().unwrap_or_else(|p| p.into_inner()).take();
        drop(old);
    }
    /// Signal all workers, including workers waiting for a retry or a permit.
    pub fn cancel(&self) {
        self.control.cancel()
    }

    fn lock(&self) -> Result<MutexGuard<'_, Option<State>>> {
        self.state.lock().map_err(|_| Fault::Closed)
    }
    fn access<T>(&self, op: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
        let mut state = self.lock()?;
        let state = state.as_mut().ok_or(Fault::Closed)?;
        self.control.check()?;
        op(state)
    }
    fn verified<T>(&self, result: Result<T>) -> Result<T> {
        if matches!(result, Err(Fault::Auth)) {
            let expired = self.access(|s| {
                let verified = s.index.verified;
                s.index = Index {
                    generation: s.index.generation.wrapping_add(1),
                    ..Index::default()
                };
                Ok(verified)
            })?;
            if expired {
                return Err(Fault::Expired);
            }
        }
        self.control.check()?;
        result
    }

    /// Validate the dashboard with one GET. Do not retry, follow redirects, read
    /// history or cache enrollments. This checks session usability, not ownership.
    pub fn check_session(&self) -> Result<()> {
        let (session, generation) = self.access(|s| Ok((s.session.clone(), s.index.generation)))?;
        self.verified(session.check_session(&self.control))?;
        self.access(|s| {
            if generation != s.index.generation {
                return Err(Fault::Missing);
            }
            s.index.verified = true;
            Ok(())
        })
    }

    /// Refresh enrollments. Discard old references before the first request,
    /// even if the refresh fails. The last refresh started owns the index.
    pub fn courses(&self, filter: CourseFilter) -> Result<CourseList> {
        if filter.semester.as_deref().is_some_and(|s| !terms::valid(s)) {
            return Err(Fault::Invalid);
        }
        let (session, generation) = self.access(|s| {
            s.index = Index {
                generation: s.index.generation.wrapping_add(1),
                verified: s.index.verified,
                ..Index::default()
            };
            Ok((s.session.clone(), s.index.generation))
        })?;
        let home = self.verified(session.home_courses(&self.control))?;
        self.access(|s| {
            if generation != s.index.generation {
                return Err(Fault::Missing);
            }
            s.index.verified = true;
            Ok(())
        })?;
        let (mut courses, warning) = self.verified(session.with_history(home, &self.control))?;
        if courses.len() > MAX_COURSES {
            return Err(Fault::Limit);
        }
        self.access(|s| {
            if generation != s.index.generation {
                return Err(Fault::Missing);
            }
            s.index.courses = courses
                .iter()
                .map(|c| {
                    (
                        c.id.clone(),
                        CachedCourse {
                            course: c.clone(),
                            room_request: 0,
                        },
                    )
                })
                .collect();
            Ok(())
        })?;
        if let Some(term) = filter.semester {
            courses.retain(|c| c.semester == term);
        }
        Ok(CourseList { courses, warning })
    }

    /// Refresh one discovered classroom. The last refresh started owns its
    /// activity index, even on failure. Partial boards yield warnings.
    pub fn classroom(&self, id: &str) -> Result<CoursePlan> {
        let (session, course, generation, request) = self.access(|s| {
            let idx = &mut s.index;
            let cached = idx.courses.get_mut(id).ok_or(Fault::Missing)?;
            cached.room_request = cached.room_request.wrapping_add(1);
            idx.activities.retain(|_, cached| {
                if cached.activity.meta.course_id == id {
                    idx.attachment_count -= cached.attachments.len();
                    false
                } else {
                    true
                }
            });
            Ok((
                s.session.clone(),
                cached.course.clone(),
                idx.generation,
                cached.room_request,
            ))
        })?;
        let plan = self.verified(session.plan(&course, &self.control))?;
        self.access(|s| {
            let idx = &mut s.index;
            if generation != idx.generation
                || idx
                    .courses
                    .get(id)
                    .is_none_or(|c| c.room_request != request)
            {
                return Err(Fault::Missing);
            }
            if idx.activities.len() + plan.items.len() > MAX_INDEXED_ACTIVITIES {
                return Err(Fault::Limit);
            }
            for a in &plan.items {
                idx.activities.insert(
                    a.meta.key(),
                    CachedActivity {
                        activity: Arc::new(a.clone()),
                        detail_request: 0,
                        attachments: Vec::new(),
                    },
                );
            }
            Ok(())
        })?;
        Ok(plan)
    }

    /// Read an assignment or post using Description::key. No grading data is returned.
    pub fn detail(&self, key: &str, options: DetailOptions) -> Result<Detail> {
        let (session, activity, grant, request) = self.access(|s| {
            let cached = s.index.activities.get_mut(key).ok_or(Fault::Missing)?;
            let activity = &cached.activity;
            if activity.restricted {
                return Err(Fault::Restricted);
            }
            if !matches!(
                activity.meta.kind,
                Kind::Assignment | Kind::Post | Kind::Notice
            ) {
                return Err(Fault::Unsupported);
            }
            // Revoke prior links before I/O, including on a failed refresh.
            // An older response must not restore a previous submission opt-in.
            s.index.attachment_count -= cached.attachments.len();
            cached.attachments.clear();
            cached.detail_request = cached.detail_request.wrapping_add(1);
            Ok((
                s.session.clone(),
                activity.clone(),
                s.grant.clone(),
                cached.detail_request,
            ))
        })?;
        let html = self.verified(session.html(&activity.url, &self.control))?;
        let mut detail =
            parser::detail(&activity, &html, options.attachments, options.submissions)?;
        detail.attachments.retain(|a| {
            if a.kind != AttachmentKind::Submission
                || grant(StorageRequest {
                    activity: key,
                    attachment: Some(&a.id),
                    kind: Some(a.kind),
                })
            {
                true
            } else {
                detail.omitted_links += 1;
                false
            }
        });
        self.access(|s| {
            let cached = s.index.activities.get_mut(key).ok_or(Fault::Missing)?;
            if !Arc::ptr_eq(&cached.activity, &activity) {
                return Err(Fault::Missing);
            }
            if cached.detail_request != request {
                return if options.submissions {
                    Err(Fault::Missing)
                } else {
                    Ok(())
                };
            }
            if s.index.attachment_count + detail.attachments.len() > MAX_INDEXED_ATTACHMENTS {
                return Err(Fault::Limit);
            }
            s.index.attachment_count += detail.attachments.len();
            cached.attachments.clone_from(&detail.attachments);
            Ok(())
        })?;
        Ok(detail)
    }

    pub(crate) fn file<T>(
        &self,
        key: &str,
        id: Option<&str>,
        run: impl FnOnce(&Session, &Url, &Control) -> Result<T>,
    ) -> Result<T> {
        let (session, url, kind, grant, activity, request) = self.access(|s| {
            let cached = s.index.activities.get(key).ok_or(Fault::Missing)?;
            let activity = &cached.activity;
            if activity.restricted {
                return Err(Fault::Restricted);
            }
            let (url, kind) = if let Some(id) = id {
                let mut links = cached.attachments.iter().filter(|a| a.id == id);
                let link = links.next().ok_or(Fault::Missing)?;
                if links.next().is_some() {
                    return Err(Fault::Restricted);
                }
                (link.url.clone(), Some(link.kind))
            } else if activity.meta.kind == Kind::File {
                (activity.url.clone(), None)
            } else {
                return Err(Fault::Restricted);
            };
            Ok((
                s.session.clone(),
                url,
                kind,
                s.grant.clone(),
                activity.clone(),
                cached.detail_request,
            ))
        })?;
        if !grant(StorageRequest {
            activity: key,
            attachment: id,
            kind,
        }) {
            return Err(Fault::Restricted);
        }
        // The host may take time to obtain approval. Check the discovery again
        // without holding the client lock while invoking the host.
        self.access(|s| {
            let cached = s.index.activities.get(key).ok_or(Fault::Missing)?;
            if !Arc::ptr_eq(&cached.activity, &activity) || cached.detail_request != request {
                return Err(Fault::Missing);
            }
            Ok(())
        })?;
        self.verified(run(&session, &url, &self.control))
    }
}

impl Drop for LearnUsClient {
    fn drop(&mut self) {
        self.close()
    }
}
#[cfg(test)]
mod tests;
