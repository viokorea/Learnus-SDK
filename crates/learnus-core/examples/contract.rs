//! Emit independent Rust results for cross-language contract tests.
use learnus_core::*;
use serde::Serialize;
use serde_json::{Value, json};
fn emit<T: Serialize>(result: Result<T>) -> Value {
    match result {
        Ok(x) => json!(x),
        Err(e) => json!({"error":e}),
    }
}
fn main() -> Result<()> {
    let c = LearnUsClient::synthetic()?;
    let check = emit(c.check_session().map(|()| json!({"verified":true})));
    let courses = emit(c.courses(Default::default()));
    let filtered = emit(c.courses(CourseFilter {
        semester: Some("2026-2".into()),
    }));
    let room = emit(c.classroom("42"));
    let task = emit(c.detail("42:a:21", Default::default()));
    let submissions = emit(c.detail(
        "42:a:21",
        DetailOptions {
            submissions: true,
            ..Default::default()
        },
    ));
    let notice = emit(c.detail("42:n:31", Default::default()));
    let metadata = emit(c.metadata("42:f:20", None));
    let attachment = emit(c.metadata("42:a:21", Some("658a72bb35f620dd")));
    let verify = emit(c.stream("42:f:20", None, |_| Ok(())));
    let restricted = emit(c.stream("42:f:23", None, |_| Ok(())));
    let video = emit(c.stream("42:v:22", None, |_| Ok(())));
    let unsupported = emit(c.detail("42:f:20", Default::default()));
    let missing = emit(c.classroom("55"));
    let invalid = emit(c.courses(CourseFilter {
        semester: Some("bad".into()),
    }));
    let empty = emit(c.classroom("7"));
    let warning = emit(c.classroom("99"));
    let expired = emit(c.classroom("100"));
    println!(
        "{}",
        json!({"check":check,"courses":courses,"filtered":filtered,"room":room,"task":task,
        "submissions":submissions,"notice":notice,"metadata":metadata,"attachment":attachment,
        "verify":verify,"restricted":restricted,"video":video,"unsupported":unsupported,
        "missing":missing,"invalid":invalid,"empty":empty,"warning":warning,"expired":expired})
    );
    Ok(())
}
