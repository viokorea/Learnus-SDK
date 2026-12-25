# LearnUs SDK

**Unofficial, read-only client for personal backups.** One Rust implementation
discovers LearnUs courses, reads classroom and board metadata, and streams
individually authorized files. Rust, Python, the `learnus` CLI and LearnUs Archive
use the same protocol implementation.

[한국어](README.ko.md) · [API](docs/API.md) · [Verification](docs/VERIFICATION.md) · [Benchmarks](docs/BENCHMARKS.md) · [Security](SECURITY.md)

**Use only your own materials that you have permission to save, for personal
backup.** Do not collect other users' submissions, share course material or
circumvent access controls. [MIT](LICENSE) applies to SDK code. It grants no
rights to university systems or content. This project is unaffiliated with the
school or platform operator.

## What works in this candidate

| Surface | Evidence and boundary |
|---|---|
| Rust | Independent `learnus-core` with default features. Rust 1.88 checked on Linux. An approved Archive host validated one dashboard read after user-driven sign-in on Windows. |
| Python | `learnus-sdk` 0.1.0rc1, import `learnus`. Installed Windows x64 and manylinux 2.28 x86-64 ABI3 wheels. Synthetic and replay sources only. |
| CLI | Windows and Linux x64 executables. Read-only synthetic and replay inspector. JSON and human output. |
| Archive | Both migration branches consume the exact Core version. See [compatibility and rollback](docs/MIGRATION.md). |
| macOS | Apple Silicon and Intel cross-build evidence only. Native installation, linking, GUI runtime and wheel validation are pending. |

There is no standalone school login in Python or the CLI. Never paste a cookie,
password or signed URL into the SDK. The examples below are offline and use
only invented enrollments. Check the [release page](https://github.com/viokorea/Learnus-SDK/releases)
for published versions and supported targets.

## Quickstart

### Python

Use a virtual environment with regular CPython 3.10 or later. If the
[PyPI candidate](https://pypi.org/project/learnus-sdk/0.1.0rc1/) is available
for your platform, install with `python -m pip install --only-binary=:all: learnus-sdk==0.1.0rc1`.
The wheel needs no Rust installation. From a checkout with a compatible
locally reviewed wheel in `dist/`, use the offline command below.

```sh
python -m pip install --no-index --no-deps --only-binary=:all: --find-links dist learnus-sdk==0.1.0rc1
python -X utf8 examples/explore.py
```

```python
from learnus import CourseFilter, LearnUsClient

with LearnUsClient.synthetic() as client:
    client.check_session()
    listing = client.courses(CourseFilter(semester="2026-2"))
    for course in listing:
        room = client.classroom(course.id)
        for item in room.activities:
            print(item.key, item.kind, item.name)
    print(client.detail("42:a:21").deadline)
```

The first activity is `42:f:20`. The deadline is `2026-09-08 23:59`. In your
application, inspect `listing.warning` and `room.warning` for partial results.

### Rust

From the checkout, run `cargo run --locked -p learnus-core --example explore`.
For a project beside this checkout, add the following dependency.

```toml
[dependencies]
learnus-core = { path = "../Learnus-SDK/crates/learnus-core", version = "=0.1.0-rc.1" }
```

```rust
use learnus_core::{LearnUsClient, Result};

fn main() -> Result<()> {
    let client = LearnUsClient::synthetic()?;
    let courses = client.courses(Default::default())?;
    let room = client.classroom(&courses.courses[0].id)?;
    for activity in room.items {
        println!("{} {}", activity.meta.key(), activity.meta.name);
    }
    client.close();
    Ok(())
}
```

See the [Rust guide](crates/learnus-core/README.md) for the session contract,
bounded streaming and lifecycle. Generate local rustdoc with
`cargo doc --locked -p learnus-core --no-deps --open`.

### CLI

Install from the checkout with `cargo install --locked --path crates/learnus-cli`
or invoke `dist/learnus-win32-amd64.exe` or `dist/learnus-linux-x86_64` directly.
On Linux restore the executable bit after copying if necessary.

```sh
learnus doctor
learnus --synthetic --json courses --semester 2026-2
learnus --synthetic course 42
learnus --synthetic detail 42:a:21
learnus --synthetic metadata 42:f:20
learnus --synthetic verify 42:f:20
```

`metadata` can return an unknown length. `verify` counts 24 synthetic bytes
and prints a SHA-256 receipt without saving them. Try `42:f:23` for a denial.
See [CLI examples](crates/learnus-cli/README.md) for replay and exit codes.

## Dependency direction

```text
Rust application ──────────────────────┐
learnus CLI (clap) ────────────────────┤
Python dataclasses → PyO3 ABI3 ────────┼─→ learnus-core
Archive worker → login / DTO adapter ──┘     ├─ parser, terms, model, errors
                                             ├─ policy, cancellation, stream
                                             └─ blocking HTTP | synthetic | replay
```

Tauri, Svelte, database, Drive, scheduler, filesystem publishing, video handling
and FFmpeg stay in Archive. Site layout changes belong in **one parser** in Core.

## Development

Start with [CONTRIBUTING](CONTRIBUTING.md) for a local build and a fixture change,
[decisions](docs/DECISIONS.md) for tradeoffs, [release checks](docs/RELEASE.md)
for producing a candidate, and [third-party inventory](docs/THIRD_PARTY.md)
for dependency notices. [CHANGELOG](CHANGELOG.md) tracks compatibility.
