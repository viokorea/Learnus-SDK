use super::{Control, Fault, Result};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

// Bound expanded metadata separately from input bytes. A single course or
// section label may otherwise be copied into thousands of activities.
pub(crate) const MAX_LABEL_BYTES: usize = 4096;
pub(crate) const MAX_LINK_BYTES: usize = 8192;
pub(crate) const MAX_COURSES: usize = 4096;
pub(crate) const MAX_PLAN: usize = 8192;
pub(crate) const MAX_ATTACHMENTS: usize = 512;
pub(crate) const MAX_INDEXED_ACTIVITIES: usize = 32768;
pub(crate) const MAX_INDEXED_ATTACHMENTS: usize = 8192;

/// Bounds apply to the whole session, including all cloned workers.
#[derive(Debug, Clone, Copy)]
pub struct RequestPolicy {
    /// HTTP timeout from 50 ms through 120 s. Defaults to 45 s. HEAD is capped at 12 s.
    pub timeout: Duration,
    /// Additional GET attempts before delivery starts, from zero through two. Defaults to two.
    pub retries: u8,
    /// Minimum spacing between request starts, 200 ms through 60 s. Defaults to 300 ms.
    pub min_interval: Duration,
    /// Maximum outstanding HTTP responses, one through four. Defaults to two.
    pub concurrency: usize,
    /// Total board-page budget per classroom, one through 500. Defaults to 50.
    pub max_pages: usize,
    /// Maximum bytes per streamed file. Must be positive. Defaults to 512 MiB.
    pub max_file_bytes: u64,
}

impl Default for RequestPolicy {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(45),
            retries: 2,
            min_interval: Duration::from_millis(300),
            concurrency: 2,
            max_pages: 50,
            max_file_bytes: 512 * 1024 * 1024,
        }
    }
}
impl RequestPolicy {
    pub(crate) fn validate(self) -> Result<Self> {
        if !(Duration::from_millis(50)..=Duration::from_secs(120)).contains(&self.timeout)
            || self.retries > 2
            || !(1..=4).contains(&self.concurrency)
            || !(Duration::from_millis(200)..=Duration::from_secs(60)).contains(&self.min_interval)
            || !(1..=500).contains(&self.max_pages)
            || self.max_file_bytes == 0
        {
            return Err(Fault::Invalid);
        }
        Ok(self)
    }
}

#[derive(Default)]
struct State {
    active: usize,
    next: Option<Instant>,
}

#[derive(Clone, Default)]
pub(crate) struct Gate(Arc<Mutex<State>>);

// The permit is stored in response extensions until the body is dropped.
pub(crate) struct Permit(Gate);
impl Drop for Permit {
    fn drop(&mut self) {
        if let Ok(mut state) = self.0.0.lock() {
            state.active -= 1;
        }
    }
}
impl Gate {
    pub(crate) fn acquire(&self, p: &RequestPolicy, ctrl: &Control) -> Result<Arc<Permit>> {
        let start = Instant::now();
        loop {
            ctrl.check()?;
            let delay = {
                let mut state = self.0.lock().map_err(|_| Fault::Closed)?;
                let now = Instant::now();
                if state.active >= p.concurrency {
                    if start.elapsed() >= p.timeout {
                        return Err(Fault::Busy);
                    }
                    Duration::from_millis(25)
                } else if let Some(next) = state.next.filter(|v| *v > now) {
                    if next - now > Duration::from_secs(120) {
                        return Err(Fault::Busy);
                    }
                    next - now
                } else {
                    state.active += 1;
                    state.next = Some(now + p.min_interval);
                    return Ok(Arc::new(Permit(self.clone())));
                }
            };
            ctrl.wait(delay)?;
        }
    }
    pub(crate) fn defer(&self, delay: Duration) -> Result<()> {
        let mut state = self.0.lock().map_err(|_| Fault::Closed)?;
        let now = Instant::now();
        // Overflowing hints must not result in an immediate retry.
        let next = now
            .checked_add(delay)
            .unwrap_or_else(|| now + Duration::from_secs(86400));
        state.next = state.next.max(Some(next));
        Ok(())
    }
}
