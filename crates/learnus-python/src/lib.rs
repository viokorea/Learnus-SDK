//! Python owns the callback. Core owns the protocol, lifecycle and file bounds.
use learnus_core::{CourseFilter, DetailOptions, Fault, LearnUsClient, RequestPolicy, Result};
use pyo3::{create_exception, exceptions::PyException, prelude::*, types::PyBytes};
use serde::Serialize;
use std::panic::{AssertUnwindSafe, catch_unwind};

create_exception!(_native, CoreError, PyException);

fn guarded<T>(task: impl FnOnce() -> Result<T>) -> Result<T> {
    catch_unwind(AssertUnwindSafe(task)).unwrap_or(Err(Fault::Invalid))
}
fn exception(e: Fault) -> PyErr {
    CoreError::new_err(e.code())
}

fn invoke<T: Serialize>(
    py: Python<'_>,
    task: impl FnOnce() -> Result<T> + Send,
) -> PyResult<String> {
    py.detach(|| guarded(|| serde_json::to_string(&task()?).map_err(|_| Fault::Parse)))
        .map_err(exception)
}

#[pyclass(frozen, module = "learnus._native")]
struct NativeClient(LearnUsClient);

#[pymethods]
impl NativeClient {
    #[staticmethod]
    fn replay(py: Python<'_>, fixture: &[u8]) -> PyResult<Self> {
        py.detach(|| guarded(|| LearnUsClient::builder().replay(fixture).map(Self)))
            .map_err(exception)
    }
    #[staticmethod]
    fn synthetic(py: Python<'_>, max_pages: usize, max_file_bytes: u64) -> PyResult<Self> {
        py.detach(|| {
            guarded(|| {
                LearnUsClient::builder()
                    .request_policy(RequestPolicy {
                        max_pages,
                        max_file_bytes,
                        ..Default::default()
                    })
                    .synthetic()
                    .map(Self)
            })
        })
        .map_err(exception)
    }
    fn check_session(&self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| guarded(|| self.0.check_session()))
            .map_err(exception)
    }
    fn courses(&self, py: Python<'_>, semester: Option<String>) -> PyResult<String> {
        invoke(py, || self.0.courses(CourseFilter { semester }))
    }
    fn classroom(&self, py: Python<'_>, course_id: String) -> PyResult<String> {
        invoke(py, || self.0.classroom(&course_id))
    }
    fn detail(
        &self,
        py: Python<'_>,
        key: String,
        attachments: bool,
        submissions: bool,
    ) -> PyResult<String> {
        invoke(py, || {
            self.0.detail(
                &key,
                DetailOptions {
                    attachments,
                    submissions,
                },
            )
        })
    }
    fn metadata(
        &self,
        py: Python<'_>,
        key: String,
        attachment: Option<String>,
    ) -> PyResult<String> {
        invoke(py, || self.0.metadata(&key, attachment.as_deref()))
    }
    fn stream(
        &self,
        py: Python<'_>,
        key: String,
        callback: Py<PyAny>,
        attachment: Option<String>,
    ) -> PyResult<String> {
        let mut failure = None;
        let result = invoke(py, || {
            self.0.stream(&key, attachment.as_deref(), |data| {
                Python::attach(|py| {
                    callback
                        .call1(py, (PyBytes::new(py, data),))
                        .map(|_| ())
                        .map_err(|err| {
                            failure = Some(err);
                            Fault::Sink
                        })
                })
            })
        });
        if let Some(err) = failure {
            return Err(err);
        }
        result
    }
    fn close(&self, py: Python<'_>) {
        py.detach(|| self.0.close());
    }
    fn cancel(&self) {
        self.0.cancel();
    }
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<NativeClient>()?;
    m.add("CoreError", m.py().get_type::<CoreError>())?;
    m.add("BUFFER_BYTES", learnus_core::BUFFER_BYTES)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn panic_stays_inside_boundary() {
        assert_eq!(
            super::guarded::<()>(|| panic!("synthetic panic")),
            Err(super::Fault::Invalid)
        );
    }
}
