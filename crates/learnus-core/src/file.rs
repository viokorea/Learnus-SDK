//! Streaming without a destination path, a temporary file, or a body-sized allocation.
use crate::{
    Control, Fault, LearnUsClient, Result,
    parser::resource_download,
    policy::hex,
    transport::{Session, content_type, page_text},
};
use reqwest::{Url, blocking::Response, header};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;

/// Maximum size of a chunk passed to the sink.
pub const BUFFER_BYTES: usize = 64 * 1024;

/// A missing length means unknown. Zero is a valid known length.
#[derive(Debug, Serialize)]
pub struct FileMetadata {
    /// Normalized MIME type without parameters, if known.
    pub content_type: Option<String>,
    /// Declared byte length, including a possible zero, if known.
    pub content_length: Option<u64>,
}
/// Returned only after a complete, successful read.
#[derive(Debug, Serialize)]
pub struct Receipt {
    /// Number of bytes successfully passed to the callback.
    pub bytes: u64,
    /// Lowercase hexadecimal SHA-256 of those bytes.
    pub sha256: String,
}
fn html(response: &Response) -> bool {
    matches!(
        content_type(response).as_str(),
        "text/html" | "application/xhtml+xml"
    )
}
fn inspect(response: &Response, max: u64) -> Result<FileMetadata> {
    let mime = content_type(response);
    let h = response.headers();
    let disposition = h
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next());
    if !disposition.is_some_and(|s| s.trim().eq_ignore_ascii_case("attachment"))
        || h.get_all(header::CONTENT_DISPOSITION).iter().count() != 1
        || h.get_all(header::CONTENT_TYPE).iter().count() != 1
        || h.contains_key(header::CONTENT_RANGE)
        || h.get_all(header::CONTENT_ENCODING)
            .iter()
            .any(|v| v != "identity")
        || !matches!(
            mime.as_str(),
            "application/pdf"
                | "text/plain"
                | "text/csv"
                | "application/zip"
                | "application/octet-stream"
                | "image/png"
                | "image/jpeg"
                | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                | "application/vnd.openxmlformats-officedocument.presentationml.presentation"
                | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        )
        || response
            .url()
            .path()
            .to_ascii_lowercase()
            .ends_with(".m3u8")
    {
        return Err(Fault::Restricted);
    }
    let content_length = if h.contains_key(header::TRANSFER_ENCODING) {
        None
    } else {
        h.get(header::CONTENT_LENGTH)
            .map(|v| {
                v.to_str()
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or(Fault::Parse)
            })
            .transpose()?
    };
    if content_length.is_some_and(|n| n > max) {
        return Err(Fault::Limit);
    }
    Ok(FileMetadata {
        content_type: Some(mime),
        content_length,
    })
}
impl LearnUsClient {
    /// HEAD only. A landing page or unsupported HEAD has unknown size and type.
    /// Every GET must independently establish attachment disposition.
    pub fn metadata(&self, key: &str, attachment: Option<&str>) -> Result<FileMetadata> {
        self.file(key, attachment, |session, url, ctrl| {
            let res = match session.head(url, ctrl) {
                Ok(r) if !html(&r) => r,
                Ok(_) | Err(Fault::Unsupported) => {
                    return Ok(FileMetadata {
                        content_type: None,
                        content_length: None,
                    });
                }
                Err(e) => return Err(e),
            };
            inspect(&res, session.policy.max_file_bytes)
        })
    }

    /// Deliver bounded chunks. On any error discard partial output. Once delivery
    /// starts, no automatic retry can repeat bytes or invoke the sink again.
    pub fn stream(
        &self,
        key: &str,
        attachment: Option<&str>,
        mut sink: impl FnMut(&[u8]) -> Result<()>,
    ) -> Result<Receipt> {
        self.file(key, attachment, |session, url, ctrl| {
            let mut res = open(session, url, ctrl)?;
            let max = session.policy.max_file_bytes;
            let meta = inspect(&res, max)?;
            let mut bytes = 0u64;
            let mut hash = Sha256::new();
            let mut chunk = vec![0; BUFFER_BYTES];
            loop {
                ctrl.check()?;
                let read = res.read(&mut chunk);
                ctrl.check()?;
                let n = read.map_err(Fault::read_error)?;
                if n == 0 {
                    break;
                }
                bytes = bytes
                    .checked_add(n as u64)
                    .filter(|v| *v <= max)
                    .ok_or(Fault::Limit)?;
                if meta.content_length.is_some_and(|len| bytes > len) {
                    return Err(Fault::Partial);
                }
                hash.update(&chunk[..n]);
                sink(&chunk[..n])?;
            }
            if meta.content_length.is_some_and(|len| len != bytes) {
                return Err(Fault::Partial);
            }
            Ok(Receipt {
                bytes,
                sha256: hex(&hash.finalize()),
            })
        })
    }
}
fn open(session: &Session, url: &Url, ctrl: &Control) -> Result<Response> {
    let res = session.get(url, ctrl, None)?;
    if !html(&res) {
        return Ok(res);
    }
    let body = page_text(res, ctrl)?;
    let link = resource_download(url, &body).map_err(|_| Fault::Restricted)?;
    let res = session.get(&link, ctrl, None)?;
    if html(&res) {
        page_text(res, ctrl)?;
        return Err(Fault::Restricted);
    }
    Ok(res)
}
