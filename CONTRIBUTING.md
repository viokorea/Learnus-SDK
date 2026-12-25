# Contributing to LearnUs SDK

This is an unofficial, read-only SDK. All development and CI examples run on
invented data or local HTTP peers. Use only your own material that you are
permitted to save for personal backup. Please read [SECURITY](SECURITY.md)
before submitting any report.

## Get a local build

Start in the SDK checkout. For Rust alone, use a current stable toolchain
(minimum tested with the lockfile is 1.88.0), the platform's native compiler
and a working linker. The full suite below uses Rust 1.100.1, rustfmt, Clippy,
a regular 64-bit CPython 3.10 interpreter with venv and pip, and Git. On Linux
install the C/C++ build tools and CMake needed by the TLS provider. Windows
uses the Visual Studio C++ build tools and Windows SDK. Native macOS builds
require the Xcode command line tools.

```sh
cargo build --locked -p learnus-core --no-default-features
cargo test --locked -p learnus-core --all-features
cargo run --locked --example explore
cargo run --locked -p learnus-cli -- --synthetic --json course 42
python -m venv .venv
```

Activate the environment with `.venv\Scripts\Activate.ps1` in PowerShell
or `source .venv/bin/activate` in a POSIX shell. In a disposable environment,
run the following. The wheel job replaces any previously installed copy of
`learnus-sdk` in that environment. Use the [manylinux container](docs/RELEASE.md)
for a distributable Linux wheel.

```sh
python -m pip install -r requirements-dev.txt
python scripts/verify.py quality core wheel
python -m pip download --only-binary=:all: --dest .work/build-tools -r requirements-build.txt
python scripts/rebuild.py --build-tools .work/build-tools
python scripts/rust_packages.py
python scripts/notices.py --check
python scripts/bench_report.py
```

The first install, toolchain setup and dependency fetch need registry access.
The SDK tests themselves require no LearnUs service, browser, user profile
or credentials. To work without registries after priming the caches,
use `cargo fetch --locked` first, then `CARGO_NET_OFFLINE=true` in that shell.
The rebuild checks the source distribution in an isolated PEP 517 environment
using the downloaded build tools. For a quick offline check using the tools
already installed in the active environment, omit `--build-tools`.
Run `python scripts/smoke.py --contracts PATH_TO_WHEEL` with each additional
interpreter on the build host. This tests a clean installation and the
packaged CLI against the Rust example. It fetches pytest after the smoke
test. Omit `--contracts` for an offline, wheel-only installation check.
Generate API docs with `cargo doc --locked --no-deps -p learnus-core`.
See [the checks](docs/VERIFICATION.md) for coverage, MSRV and platform details.

## Reproduce a layout change

1. Describe the visible symptom, client version, operating system, operation and
   [fixed error code](docs/API.md#errors). Replace all real labels and numeric
   IDs with inventions. Include no HTML exports, HAR files, screenshots of real
   sessions, headers, user paths, grades, submissions, course files, calendars,
   signatures, email addresses, identity data or credentials. Do not upload a
   real page for someone else to sanitize.
2. Write a minimal fragment from scratch in
   [synthetic fixtures](crates/learnus-core/fixtures/synthetic/). Keep a case
   for the previous structure. A local [replay document](docs/API.md#fixture-format)
   exercises a complete alternate page graph without a server. Run
   `cargo test --locked -p learnus-core --test replay`. For new layout cases
   test both the useful result and a nearby denial or malformed page.
3. Change the parser in `crates/learnus-core/src/parser.rs` or `terms.rs`.
   New read routes, transfer metadata or policy changes need focused Core
   tests. Keep selectors, authentication and request decisions out of Python,
   the CLI and the desktop UI. Preserve stable keys, the `type` field, omitted
   optional fields and sign-in failure behavior.
4. Add or adjust expected normalized output in
   [the Rust contract](crates/learnus-core/examples/contract.rs) and
   [the binding comparison](tests/test_contract.py). Map public shape changes
   to Python annotations, CLI help and [API docs](docs/API.md). Compare the
   installed wheel, including the error path. For work affecting throughput
   or memory rerun [the benchmarks](docs/BENCHMARKS.md) on the same input.
5. Keep the fixture fingerprints in the benchmark evidence meaningful.
   If the measured input changes, preserve the old evidence and remeasure the
   original and SDK on identical new inputs. Never edit measured numbers by hand.
6. A maintainer with the private app worktrees can repin the reviewed Core
   and run [the Archive regression](docs/MIGRATION.md). The public SDK builds
   without those worktrees. Include any remaining platform gaps in the change
   description.

## Review

Use a small branch with focused commits. Include a failing synthetic case,
commands run, the results, and user-visible changes in [CHANGELOG](CHANGELOG.md).
Keep `Cargo.lock` in review. Rebuild the license inventory with
`python scripts/notices.py` when dependencies change. A contributor must have
permission to supply their code under the [MIT license](LICENSE). See the
[decision record](docs/DECISIONS.md) for compatibility and deprecation rules.
Security reports go through a private channel.
