#![doc = include_str!("../README.md")]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod client;
mod file;
mod routes;
pub use client::{
    ApprovedSession, ClientBuilder, CourseFilter, CourseList, DetailOptions, LearnUsClient,
    StorageRequest,
};
pub use file::{BUFFER_BYTES, FileMetadata, Receipt};
mod error;
mod limits;
#[cfg(test)]
mod mock;
mod model;
mod parser;
mod policy;
pub mod terms;
mod transport;

pub use error::{Fault, Result};
pub use limits::RequestPolicy;
pub use model::{
    Activity, Attachment, AttachmentKind, BoardCount, Course, CoursePlan, Description, Detail,
    Kind, Lesson,
};
pub use policy::Control;

/// Only the Archive integration needs low-level HTTP responses and navigation.
#[cfg(feature = "archive")]
pub mod archive {
    pub use crate::parser::{
        allowed, detail, explicit_video_link, link_id, login_origin, number, resource_download,
        video_download,
    };
    pub use crate::policy::backoff;
    pub use crate::transport::{Session, content_type, jar, media_allowed, media_join, page_text};
    pub use crate::{HOME, HOST, HTML_LIMIT};
}

/// Fixed HTTPS origin for normal operations.
pub const HOME: &str = "https://ys.learnus.org/";
/// Host allowed to receive the in-memory school session.
pub const HOST: &str = "ys.learnus.org";
/// Hard cap on individual HTML responses, in bytes.
pub const HTML_LIMIT: u64 = 8 * 1024 * 1024;
mod synthetic;
