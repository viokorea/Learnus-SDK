# Architecture decisions

Accepted for 0.1.0-rc.1. Scope and evidence are tracked in
[verification](VERIFICATION.md), [migration](MIGRATION.md) and
[measurements](BENCHMARKS.md).

## 1. Extraction and dependency direction

The two private native branches had matching enrollment, classroom, board and
session logic. The separate SDK checkout was already available. We compared
both original trees, recorded [the baseline](baseline.md), and extracted the
shared pieces directly into this clean workspace. Keeping the private history
and app build settings out of the SDK makes every exported file reviewable.
The temporary benchmark reads only selected original sources in an ignored
working directory. The original Python CLI has no runtime role.

```text
                              ┌─ enrollment / terms / classroom / boards
desktop worker ─┐             ├─ model / error / consent / cancellation
Rust consumer ──┼─ Core API ──┤
Python → PyO3 ──┤             └─ backend
CLI → clap ─────┘                  ├─ fixed-origin blocking HTTP
                                   ├─ embedded synthetic responses
                                   └─ bounded offline replay
```

Ordinary clients use `LearnUsClient`. Archive needs raw responses for its
existing conditional transfers, its own sink and a worker control shared
with Drive. It uses the `archive` feature on the same underlying `Session`,
model and parsers. This surface is privileged, exposes ephemeral navigation
references and requires trusted desktop code. It is absent by default. The
`loopback-tests` feature enables test routing only. No client duplicates the
enrollment, classroom, board or detail parsers. App-specific player selection, media processing,
OAuth, transfer orchestration, storage, viewers and SQLite remain in Archive.

For local integration the desktop Cargo manifests specify the exact version
and sibling path, plus a reviewed source hash for offline builds. A registry
dependency can replace the sibling checkout after an approved publication
and successful installation from that registry. No automatic fall-through
to a package with a similar name is allowed.

## 2. Authentication and permission

The desktop owns its existing official, user-driven, isolated WebView login.
The Core receives only a fresh scoped in-memory jar. The high-level
`ApprovedSession` is default-deny for files. An external host can grant a
particular discovered reference only with current authorization and verified
ownership. Metadata, user consent and the school's actual permissions are
separate decisions. A transfer requires both a positive host decision and
an eligible response. The host must not replace the principal in a live jar.

Opening a browser cannot by itself deliver a scoped, authenticated session
to a process. No approved standalone callback or token exchange was supplied
or established by the authorized desktop check. Python and CLI therefore
fail closed without explicit offline input. Reconsider when a documented,
approved user-driven handoff can be tested end to end with revocation and
per-account isolation. Do not add an exported cookie file, browser database
reader, credential prompts or an unverified login callback.

## 3. Blocking I/O and session lifetime

Retain blocking reqwest and worker threads. This reuses the desktop transfer
architecture, avoids a second async parser and permits synchronous sinks
with backpressure. Python detaches the interpreter lock during Rust work.
It reacquires it just for the Python callback. Rust applications using an
async runtime must create and use the client on a blocking worker. Consider
an async transport behind the same model only if measurements justify it.

Windows and macOS use native TLS. Linux uses rustls to avoid an additional
shared OpenSSL runtime dependency in manylinux wheels. Cargo feature
unification can affect resolved dependencies. Explicitly disable automatic
redirects, built-in HTTP retries, proxies and transparent decompression.
Check origin, route and authorization again as appropriate for each response.
The rate limiter is attached to the session and holds permits until response
bodies drop. It includes bounded retries, jitter, server cooldown and a
cancellation-aware wait. Separate clients have independent limits.

The discovery index is per client. A new enrollment refresh invalidates the
old index before I/O. Each classroom and detail has its own refresh counter.
Old responses cannot restore a removed attachment or override a subsequent
restriction. User callbacks run outside state locks. If an approval callback
returns after a refresh, the SDK checks the reference again before dispatch.
`cancel` is terminal. `close` drops local references. Neither operation logs
the user out of the provider's SSO system.

## 4. Data and language boundary

Keep string identities and the original Archive serde representation of
`Description`. Retain `type` and optional fields with defaults. Add stable
keys, restriction indicators and optional warnings at the public layer.
Use display strings for dates until a reliable timezone and format are known.
Conservative filtering prevents ambiguous attachments and notice identities
from choosing a destination implicitly. Only public data crosses the normal
serialization boundary. Text fields and file names remain untrusted.

PyO3 builds one ABI3 extension for regular CPython 3.10 and newer within
each tested OS/architecture. Rust serializes the shared public representation
to JSON for the thin typed facade. This costs time and allocations measured in
[the benchmark](BENCHMARKS.md). The explicit mapping keeps Python exceptions
and dataclasses easy to audit. Binary payloads take a separate bounded callback
path. No alternate Python network stack or raw URL method is exposed. Test
the packaged wheel and recompile the sdist in an empty target directory so
a previous build cannot make a broken candidate appear usable.

## 5. Compatibility and versions

The Core, binding crate and CLI share one SemVer value. The wheel uses its
equivalent PEP 440 spelling. Pre-release consumers and the desktop pin the
full candidate. The tested MSRV is Rust 1.88 with the checked lockfile. Review
an MSRV or minimum Python change as a compatibility change. No Intel Mac,
free-threaded CPython, PyPy, musl or untested OS support is implied.

- Before 1.0, put incompatible public changes in a new minor line and explain
  the migration. A candidate may be replaced by a new candidate before final
  release. Never reuse an already published version.
- From 1.0, additive public API changes go to a minor release. Breaking changes
  need a major version. Deprecate for at least one intervening minor release
  before normal removal. Use Rust deprecation attributes, Python warnings and
  CLI help plus the changelog. Document urgent security removals immediately.
- Serialize machine-readable errors with `Fault::code()`. Preserve documented
  JSON names, nullable fields and stable Archive keys. Test new enum variants
  for Rust match compatibility. Treat identity or persisted schema changes as
  migration work with reader compatibility and rollback evidence.
- The Archive feature is a coordinated integration boundary. Its app mapping
  collapses several SDK errors to legacy UI variants. Update it together with
  both private consumers. A site-layout repair should usually change just
  Core fixtures, the parser and pins.

## 6. Distribution and ownership

The owner confirmed extraction rights and selected [MIT](../LICENSE) for SDK
code. The personal-backup guidance applies to handling school material.
Inspect dependency declarations and bundled notices separately. Cargo
publication is disabled. Automatic CI has no registry authentication.
The Python registry workflow requires explicit manual dispatch, review
evidence and a registry-side trusted publisher. Only the isolated upload job
has OIDC permissions. The public review contains the three Python wheels,
one sdist and a manifest. CI builds and tests the Rust packages locally on
the runner and excludes them from uploads. The local release process builds a source snapshot from tracked
Git files and records binary, wheel and source hashes. These are unsigned
review artifacts. See the [release checklist](RELEASE.md).

## 7. Verification after publication

The [published release](evidence/0.1.0rc1/README.md) preserves the exact
reviewed Git revision. Store its distribution hashes separately from local
rebuilds. That lets an independent installation check reject unexpected
downloads before importing the extension. A read-only manual workflow runs
that check without access to the publishing environment. Keep ordinary
fixture tests independent of the public registry's release state so future
versions can be developed and tested before they exist on PyPI.
