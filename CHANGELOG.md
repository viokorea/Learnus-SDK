# Changelog

## 0.1.0-rc.1 · unreleased

Rust and CLI use `0.1.0-rc.1`. Python distribution `learnus-sdk` uses
`0.1.0rc1` and imports as `learnus`.

### Added

- Independent blocking Rust Core for dashboard and historical discovery, term
  classification, classroom activities, supported board pagination, details,
  explicit submission references and bounded file inspection and streaming.
- Stable Archive keys, typed warnings and errors, per-session request limits,
  cancellation, in-memory host authentication and local logout.
- Python ABI3 wheel with typed immutable models, context management and
  callback-based streaming. Read-only CLI with human and JSON output.
- Built-in synthetic examples, versioned local replay, cross-client contracts,
  loopback transport tests, measured benchmarks, CI and local review artifacts.
- License texts in Python wheels and source distributions, a loopback package
  index smoke test and a separate manual workflow for an approved first release.
- Desktop adaptation in both private worktrees. Existing database schemas and
  document identities are preserved.

### Hardening during candidate testing

- Avoided leaking local build paths from Python package metadata. Checked
  wheel records before and after normalization and rebuilt source archives in
  fresh target directories.
- Restricted stale discoveries, overlapping refreshes, duplicate identities,
  unauthorized attachment aliases, server denials and expanded metadata.
- Cached constant selectors, reduced repeated DOM attribute scans and kept the
  synthetic benchmark independent of the network backend.

### Known limits

Standalone live authentication is unavailable. Native macOS execution, linked
app and wheel installation remain unverified. The [verification report](docs/VERIFICATION.md)
details the measurements and outstanding release gates. No registry or public
release has been made.

See [versioning and deprecation](docs/DECISIONS.md#5-compatibility-and-versions)
before changing an API, a serialized field or a persisted key.
