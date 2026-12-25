//! Cooperative control shared by clients and desktop workers.
use sha2::{Digest, Sha256};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, SystemTime},
};

use crate::{Fault, Result};
/// Cloneable, cooperative worker stop signal shared with Archive.
#[derive(Clone, Default)]
pub struct Control {
    cancelled: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl Control {
    /// Permanently cancel work using this signal.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release)
    }
    /// Request a pause. Start a fresh control when resuming.
    pub fn pause(&self) {
        self.paused.store(true, Ordering::Release)
    }
    /// Return a terminal error if cancellation or pause has been requested.
    pub fn check(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Acquire) {
            Err(Fault::Cancelled)
        } else if self.paused.load(Ordering::Acquire) {
            Err(Fault::Paused)
        } else {
            Ok(())
        }
    }
    /// Wait in short intervals while observing cancellation and pause.
    pub fn wait(&self, mut duration: Duration) -> Result<()> {
        while !duration.is_zero() {
            self.check()?;
            let interval = duration.min(Duration::from_millis(100));
            thread::sleep(interval);
            duration -= interval;
        }
        self.check()
    }
}

pub fn digest(data: impl AsRef<[u8]>) -> String {
    hex(&Sha256::digest(data.as_ref()))
}
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Parse a server retry hint or compute exponential backoff with bounded jitter.
pub fn backoff(attempt: u32, hint: Option<&str>) -> Duration {
    if let Some(s) = hint {
        let s = s.trim();
        if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
            return Duration::from_secs(s.parse::<u64>().unwrap_or(u64::MAX));
        }
        if let Ok(time) = httpdate::parse_http_date(s) {
            return time.duration_since(SystemTime::now()).unwrap_or_default();
        }
    }
    Duration::from_millis((500u64 << attempt.min(6)) + rand::random_range(0..300))
}

#[cfg(test)]
mod tests;
