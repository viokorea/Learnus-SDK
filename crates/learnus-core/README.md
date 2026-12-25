# learnus-core

Unofficial, blocking, read-only LearnUs client. Use only materials you are
authorized to keep for **personal backup**. Do not redistribute course material.
The MIT license applies to SDK code. It grants no rights to LearnUs content.

## Try the embedded example

This runs without a network, an account or a filesystem. Discover courses before
opening a classroom. Use the returned activity keys for detail and file requests.

```rust
use learnus_core::{CourseFilter, LearnUsClient, Result};

fn main() -> Result<()> {
    let client = LearnUsClient::synthetic()?;
    client.check_session()?;
    let list = client.courses(CourseFilter { semester: Some("2026-2".into()) })?;
    assert!(list.warning.is_none());
    let room = client.classroom(&list.courses[0].id)?;
    assert_eq!(room.items[0].meta.key(), "42:f:20");
    let task = client.detail("42:a:21", Default::default())?;
    assert_eq!(task.deadline.as_deref(), Some("2026-09-08 23:59"));
    assert_eq!(client.metadata("42:f:20", None)?.content_length, None);
    let receipt = client.stream("42:f:20", None, |chunk| {
        assert!(chunk.len() <= learnus_core::BUFFER_BYTES);
        Ok(())
    })?;
    assert_eq!(receipt.bytes, 24);
    client.close();
    Ok(())
}
```

## Session boundary

A trusted host can supply [ApprovedSession] after an approved, user-driven
authentication flow. Use a fresh in-memory session for each account. The
following function expects an already authorized adapter. It does not perform
login, inspect browser profiles or grant file access.

```rust
use learnus_core::{ApprovedSession, LearnUsClient, RequestPolicy, Result};

fn open(session: ApprovedSession) -> Result<LearnUsClient> {
    let client = LearnUsClient::builder()
        .session(session)
        .request_policy(RequestPolicy::default())
        .build()?;
    client.check_session()?;
    Ok(client)
}
```

- Run on a worker thread. Share the client through `Arc`. Never hold a UI or
  async runtime thread in a blocking operation.
- [LearnUsClient::courses] replaces the discovery index. [LearnUsClient::classroom]
  refreshes the selected course. Check both returned warning fields.
- [LearnUsClient::detail] lists instructor and notice files by default. Request
  a submission explicitly. The host must verify ownership and permission.
- [LearnUsClient::metadata] uses HEAD. A missing length is unknown. Use
  [LearnUsClient::stream] with a bounded sink. Discard partial output on error.
- [LearnUsClient::cancel] is cooperative and terminal. [LearnUsClient::close]
  clears local state. Neither operation revokes a remote SSO session.
- [ClientBuilder::replay] parses a UTF-8 synthetic fixture without network
  fallback. The `archive` feature is for the trusted desktop integration only.
  Never ship `loopback-tests` in a production application.

Run `cargo test --locked -p learnus-core` or `cargo run --locked -p learnus-core --example explore`
from the SDK workspace. The default feature set has no GUI, database, media
tool, Drive or Python dependency.
