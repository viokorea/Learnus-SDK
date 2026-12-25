//! Stable Archive metadata. Internal navigation links are never serialized.
use crate::Fault;
use reqwest::Url;
use serde::{Deserialize, Serialize};
/// Classification used in activity keys and the serialized type field.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, Hash, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Course resource or uploaded file.
    File,
    /// Assignment detail and optional attachments.
    Assignment,
    /// Course announcement.
    Notice,
    /// Q&A or resources board article.
    Post,
    /// VOD listing. High-level file access is disabled for video.
    Video,
}

/// One enrollment. URL data is omitted from the serialized representation.
#[derive(Clone, Serialize)]
pub struct Course {
    /// Opaque decimal school identifier preserved as a string.
    pub id: String,
    /// NFC-normalized display name.
    pub name: String,
    /// Canonical calendar term, 비교과 or 기타.
    pub semester: String,
    /// Ephemeral Archive navigation reference. Do not log or persist it.
    #[cfg(feature = "archive")]
    #[serde(skip)]
    pub url: Url,
    #[cfg(not(feature = "archive"))]
    #[serde(skip)]
    pub(crate) url: Url,
}

/// Compact, display-only metadata for a selected activity. It never supplies
/// a path, link, identity or download option.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Lesson {
    /// Activity label for display.
    pub title: String,
    /// Short description when available.
    pub summary: String,
    /// Source date or period text without timezone inference.
    pub period: String,
    /// True when the page uses the topics layout.
    pub topics: bool,
}
impl Lesson {
    /// Check that labels fit the Archive display bounds and omit navigation strings.
    pub fn valid(&self) -> bool {
        [&self.title, &self.summary, &self.period].iter().all(|s| {
            s.len() <= 4096
                && !s.chars().any(char::is_control)
                && !s.contains("://")
                && !s.to_ascii_lowercase().contains("token=")
        })
    }
}
/// Archive-compatible activity metadata. Legacy optional fields may be absent.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Description {
    /// Identifier of the parent enrollment.
    pub course_id: String,
    /// Course display name at discovery.
    pub course: String,
    /// Activity label at discovery.
    pub name: String,
    /// Section name or board category.
    pub week: String,
    /// Zero-based section and position in the original document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<[u32; 2]>,
    /// Optional display metadata from the classroom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lesson: Option<Lesson>,
    /// Displayed numeric board position, which can change over time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_number: Option<String>,
    /// Module or article identity within the course and kind.
    pub id: String,
    /// Activity class serialized as the field named type.
    #[serde(rename = "type")]
    pub kind: Kind,
}

impl Description {
    /// Stable Archive key in the form course-id:tag:activity-id. Never includes the title.
    pub fn key(&self) -> String {
        let tag = match self.kind {
            Kind::Notice => "n",
            Kind::Post => "p",
            Kind::File => "f",
            Kind::Assignment => "a",
            Kind::Video => "v",
        };
        format!("{}:{tag}:{}", self.course_id, self.id)
    }
}

/// A discovered activity with safe, flattened serialization.
#[derive(Clone)]
pub struct Activity {
    /// Serializable description used by Archive manifests.
    pub meta: Description,
    /// Explicitly restricted by the page. False never implies storage permission.
    pub restricted: bool,
    /// Ephemeral Archive link. Do not display, log or persist it.
    #[cfg(feature = "archive")]
    pub url: Url,
    #[cfg(not(feature = "archive"))]
    pub(crate) url: Url,
}

impl Serialize for Activity {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct View<'a> {
            key: String,
            restricted: bool,
            #[serde(flatten)]
            meta: &'a Description,
        }
        View {
            key: self.meta.key(),
            restricted: self.restricted,
            meta: &self.meta,
        }
        .serialize(serializer)
    }
}

/// Source of an attachment reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AttachmentKind {
    /// Provided with the assignment.
    Instructor,
    /// Explicitly requested personal submission.
    Submission,
    /// Linked from a board article or notice.
    Notice,
}
/// Opaque file reference scoped to a discovered detail.
#[derive(Clone, Serialize)]
pub struct Attachment {
    /// Short Archive identity derived from path and stable identifiers. No access authority.
    pub id: String,
    /// Display label. Never use it directly as a file path.
    pub name: String,
    /// Transient URL. May contain signatures. Excluded from serialized output.
    #[cfg(feature = "archive")]
    #[serde(skip)]
    pub url: Url,
    #[cfg(not(feature = "archive"))]
    #[serde(skip)]
    pub(crate) url: Url,
    /// Source area of the link.
    pub kind: AttachmentKind,
}
/// Plain-text assignment or board content. Treat all fields as untrusted data.
#[derive(Serialize)]
pub struct Detail {
    /// Page heading, falling back to the activity name.
    pub title: String,
    /// Visible text with block boundaries. Escape it before rendering in HTML.
    pub body: String,
    /// Display date if present, otherwise an empty string.
    pub date: String,
    /// Assignment deadline exactly as displayed, without timezone inference.
    pub deadline: Option<String>,
    /// Personal submission status only when explicitly requested and present.
    pub submission_status: Option<String>,
    /// Visible references. A separate storage decision is required for each file.
    pub attachments: Vec<Attachment>,
    /// Count of candidate links excluded by parsing or authorization.
    pub omitted_links: usize,
}

pub struct BoardLink {
    pub(crate) label: &'static str,
    pub(crate) url: Url,
}

/// Classroom activities and supported board pages.
#[derive(Default, Serialize)]
pub struct CoursePlan {
    /// Deduplicated rows. Serialized under activities.
    #[serde(rename = "activities")]
    pub items: Vec<Activity>,
    /// First recoverable board or pagination problem.
    pub warning: Option<Fault>,
    /// Counts for fully traversed boards.
    pub boards: Vec<BoardCount>,
}
/// Summary for one completed board traversal.
#[derive(Clone, Debug, Serialize)]
pub struct BoardCount {
    /// Enrollment containing this board.
    pub course_id: String,
    /// Normalized Archive board label.
    pub label: &'static str,
    /// Unique posts across the pages read.
    pub count: usize,
}
