# LearnUs SDK API · 0.1.0-rc.1

The public Rust interface lives in `learnus_core`. Python exposes `learnus` with
inline types, immutable dataclasses and `py.typed`. The CLI prints the same
serialized records with `--json`. Indexes belong to one client and one account.
All identifiers are strings. Treat display data as private, untrusted input.

## Choose a session

| Source | Rust | Python | CLI |
|---|---|---|---|
| Built-in example | `LearnUsClient::synthetic()?` | `LearnUsClient.synthetic()` | `--synthetic` |
| Local model of pages | `LearnUsClient::builder().replay(bytes)?` | `LearnUsClient.replay(bytes)` | `--replay` with UTF-8 stdin |
| Authorized host | `LearnUsClient::builder().session(approved).build()?` | Unavailable | Unavailable |
| No source | `Fault::Auth` on build | `AuthenticationError` | `auth` except for `doctor` |

Neither offline source can fall back to the network. Replay has no file storage
grant. Only the bundled synthetic source grants access to its fixed artificial
files. Never convert a live page dump, cookie export or personal archive into
a fixture. See [the synthetic format](#fixture-format).

The approved host supplies a new `Arc<reqwest::cookie::Jar>` from a short-lived,
user-approved login adapter. The SDK has no persistent store. Authenticate in
the host, keep the jar inside its worker and use one jar per principal. Never
extract credentials from a user's existing browser or another application.

```rust
use learnus_core::{ApprovedSession, LearnUsClient, RequestPolicy, Result};

fn verify(approved: ApprovedSession) -> Result<()> {
    let client = LearnUsClient::builder()
        .session(approved)
        .request_policy(RequestPolicy::default())
        .build()?;
    let result = client.check_session();
    client.close();
    result
}
```

`ApprovedSession::new(jar)` denies all file requests. Only install
`with_storage` when the host can make a positive, current authorization decision
for `StorageRequest { activity, attachment, kind }`. Verify the signed-in user's
ownership for `Submission`. The callback can run concurrently. Deny on uncertainty.
Activity keys, file identifiers and attachment disposition alone grant no rights.
The SDK cannot independently determine school policy or ownership from HTML.

## Read operations

Call `courses`, then `classroom`, then a detail or file operation. `check_session` is
optional. The CLI performs prerequisite discovery in the same invocation.

| Rust | Python signature and return | CLI |
|---|---|---|
| `check_session() -> Result<()>` | `check_session() -> None` | `check` returns `{"verified":true}` |
| `courses(CourseFilter) -> Result<CourseList>` | `courses(filters=CourseFilter()) -> CourseList` | `courses [--semester TERM]` |
| `classroom(&str) -> Result<CoursePlan>` | `classroom(course_id: str) -> Classroom` | `course ID` |
| `detail(&str, DetailOptions) -> Result<Detail>` | `detail(key, *, attachments=True, submissions=False) -> Detail` | `detail KEY [--no-attachments] [--submissions]` |
| `metadata(&str, Option<&str>) -> Result<FileMetadata>` | `metadata(key, attachment=None) -> FileMetadata` | `metadata KEY [--attachment ID]` |
| `stream(key, id, sink) -> Result<Receipt>` | `stream(key, callback, *, attachment=None) -> Receipt` | `verify KEY [--attachment ID]` |
| `cancel()`, `close()` | `cancel() -> None`, `close() -> None` | Process-scoped |

- `check_session` validates dashboard structure. On a live approved host this is
  one GET with retries and redirect following disabled. It neither reads history
  nor makes course IDs usable. It provides no identity or storage entitlement.
- `courses` clears the discovery index when refresh starts and merges the
  dashboard with one all-term history request. The filter controls returned rows.
  Discovery includes all the current account's merged enrollments.
- `classroom` refreshes only the selected course and forgets its previous
  activities and attachments before I/O. A stale or undiscovered key returns
  `missing`. For enrollments and each classroom, the last refresh started owns
  the cache, including on failure. Complete a refresh before a dependent request.
- `detail` accepts assignments, notices and board posts. Starting a new detail
  request revokes the previous file references, even if the refresh fails.
  The most recently started request owns the cache. Submissions require explicit opt-in
  and host authorization for the specific reference. They are never mixed into
  the assignment body. A CLI attachment command discovers ordinary attachments
  only. The CLI never saves files or verifies personal submissions.
- `metadata` sends HEAD only. An HTML landing page or unsupported HEAD returns
  unknown fields. Zero is a known length. Every GET independently checks the
  response. A grant for one user never authorizes another client.
- `stream` passes at most 65,536 bytes per callback, computes SHA-256 and returns
  a receipt only after the body and declared length agree. Consumers must handle
  partial writes and discard incomplete output on **any** failure. Rust sinks
  return `Result<()>`. Python ignores callback return values and propagates the
  callback's original exception. Raise on failure. Avoid blocking a callback
  on another request using the same client.
- `close` is idempotent local logout. It signals in-flight operations, drops
  the local session and clears references. It cannot revoke remote SSO or
  external jar clones. `cancel` is terminal. Use a fresh client to start over.
  Network waits observe cancellation after blocking I/O returns or times out.
  Work in a thread. The Python extension releases the interpreter lock for Core
  operations and reacquires it for a Python callback.

## Models and stable identifiers

| Model | Fields and semantics |
|---|---|
| `CourseFilter` | Optional `semester` accepts `YYYY-1`, `YYYY-Summer`, `YYYY-2`, `YYYY-Winter` for years 2000–2099, `비교과` and `기타`. Case sensitive. |
| `CourseList` | `courses` and nullable `warning`. Iterable in Python. Ordered by descending term rank. Conflicting terms for a historical ID become `기타` with `partial`. |
| `Course` | `id`, `name`, `semester`. Duplicate enrollment IDs collapse. Names are NFC display text. |
| `CoursePlan` / `Classroom` | `activities` (Rust `items`), `boards`, nullable `warning`. Board summaries count fully traversed boards only. |
| `Activity` | `key`, `restricted` plus flattened Rust `Description`. An explicit restriction prevents opening even a duplicate shown elsewhere. False still requires authorization. |
| `Description` | `course_id`, `course`, `name`, `week`, `id`, `type`, optional `sequence`, `lesson` and `post_number`. Rust `kind` and Python `kind` refer to `type`. |
| `Lesson` | `title`, `summary`, `period` and boolean `topics`. The optional sequence is a zero-based pair of original section and position. |
| `BoardCount` | `course_id`, `label` and deduplicated `count`. Labels are `Announcements`, `질의응답` or `자료실`. |
| `Detail` | `title`, plain `body`, `date`, optional `deadline` and `submission_status`, `attachments`, `omitted_links`. Date strings are site display values. No timezone is invented. |
| `Attachment` | `id`, `name` and `kind` of `instructor`, `submission` or `notice`. The name is a label. Never use it as an unsanitized path. |
| `FileMetadata` | Nullable `content_length` in bytes and nullable normalized `content_type`. |
| `Receipt` | `bytes` and lowercase hexadecimal `sha256`. The digest covers bytes delivered to the callback. |

`Description::key()` joins course ID, kind tag and item ID with `:`. Tags are
`f` file, `a` assignment, `n` notice, `p` board post and `v` video. A post ID
includes the board module and article separated by `-`. Examples are `42:a:21`
and `42:p:12-31`. Titles, term names and changing signatures do not form keys.
The Archive attachment identity is 16 hex characters derived from the URL
path and recognized decimal identifiers. Ambiguous references are denied.
Use keys only within an account. They are not secrets or durable permissions.

Optional description fields may be absent from JSON. Python fills them with
`None` and uses tuples for collections. Compare `dataclasses.asdict` after
omitting absent optional description fields and normalizing tuples to arrays.
Unknown additive fields should be ignored by JSON consumers. Warnings use
the same codes as errors. A warning means keep usable results and tell the user
what could not be read. Do not infer that the missing rows were deleted.

## Errors

`Fault::code()` is the stable string. All Python exceptions below derive from
`LearnUsError` and expose `.code`. Expiration derives from `AuthenticationError`.
Timeout, rate limit and partial errors derive from `NetworkError`. Empty derives
from `ParseError`. CLI operation errors exit 2 and emit one `{"error":"code"}`
on JSON stdout. Human errors use stderr. An output write failure exits 1.

| Code | Python exception | Suggested handling |
|---|---|---|
| `auth` | `AuthenticationError` | Select an available adapter. Avoid automatic re-login. |
| `expired` | `SessionExpiredError` | Drop the old client and request fresh approval. |
| `forbidden` | `ForbiddenError` | Stop. The server denied access. |
| `restricted` | `RestrictedError` | Stop. Access or storage is uncertain or explicitly blocked. |
| `missing` | `MissingError` | Check IDs and discovery order before refreshing. |
| `unsupported` | `UnsupportedError` | The operation or response is outside the supported subset. |
| `empty` | `EmptyError` | No usable detail in a recognized layout. |
| `parse` | `ParseError` | Inspect the layout with a new synthetic fixture. |
| `network` | `NetworkError` | Report transport failure after bounded attempts. |
| `busy` | `RateLimitError` | Respect the cooldown. Do not spin or create new clients to retry. |
| `timeout` | `RequestTimeoutError` | Stop or retry later within policy. |
| `partial` | `PartialError` | Discard incomplete bytes. Keep successful metadata if returned as a warning. |
| `cancelled`, `paused` | `CancelledError` | Stop this worker. Pause is an Archive control. |
| `limit` | `LimitError` | Reduce scope and review any safety limit. |
| `invalid` | `InvalidError` | Check configuration, term or fixture syntax. |
| `closed` | `ClosedError` | Start a new client. |
| `sink` | `SinkError` | Check destination capacity or permissions. Python callback exceptions propagate unchanged. |

## Request policy

| Parameter | Default | Accepted values |
|---|---|---|
| `timeout` | 45 s | 50 ms to 120 s. Connect timeout 10 s and HEAD cap 12 s. |
| `retries` | 2 | 0–2 additional transient GET attempts before delivery. |
| `min_interval` | 300 ms | 200 ms to 60 s between starts. |
| `concurrency` | 2 | 1–4 outstanding responses per session. |
| `max_pages` | 50 | 1–500 board pages across a classroom. The Archive adapter uses 500. |
| `max_file_bytes` | 512 MiB | Positive `u64`. Applied to headers and counted bytes. |

Rust sets these via `ClientBuilder::request_policy`. Python's synthetic
constructor exposes `max_pages` and `max_file_bytes`. The fixed HTML and replay
limits are 8 MiB each. The parser limits links to 8 KiB, expanded labels to
4 KiB, enrollments to 4,096, activities per classroom to 8,192 and attachments
per detail to 512. A client indexes at most 32,768 activities and 8,192
attachments. Limits are additional protections, not a sandbox for hostile input.

## Fixture format

[replay.json](../crates/learnus-core/fixtures/synthetic/replay.json) is a
complete example. The only top-level fields are `version` (integer 1) and
`pages` (up to 512 canonical root-relative read routes mapped to HTML strings).
Include `/`. Omit headers, credentials, origins, fragments and redirects.
Missing pages yield `missing`. Use a synthetic dashboard marker even for a
signed-in account with zero courses. Replay always denies file access.

```python
from pathlib import Path
from learnus import LearnUsClient

fixture = Path("crates/learnus-core/fixtures/synthetic/replay.json")
with LearnUsClient.replay(fixture.read_bytes()) as client:
    client.check_session()
    assert next(iter(client.courses())).semester == "2026-Summer"
    client.classroom("8")
    assert client.detail("8:a:80").body == "점검"
```

See [the verification report](VERIFICATION.md) for platform evidence and
[the threat model](../SECURITY.md) for the trusted-host boundary.
