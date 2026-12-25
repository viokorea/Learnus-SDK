# Security and responsible use

LearnUs SDK is unofficial. Only back up your own material that you are allowed
to save, for personal use. A course enrollment, accessible link or server
response cannot establish permission to store or redistribute a resource.
The MIT license covers SDK code. It grants no access to school systems or
content. Follow the provider's rules and stop if permission is uncertain.

See Yonsei's [notice on course materials and exam questions](https://www.yonsei.ac.kr/bbs/sc/58/945000/artclView.do)
for the university's guidance on unauthorized copying and sharing, account
sharing and circumventing restrictions. This guidance provides no permission
for automated retrieval or third-party sign-in. Check course-specific terms
before saving anything. Never put real materials in fixtures or bug reports.

## Report privately

Report suspected credential exposure, authorization problems or unsafe
downloads privately to the repository owner. Use the repository's **Security**
tab and **Report a vulnerability** when private reporting is enabled. For a
private checkout use the owner's existing private project contact. If neither
is available, request a private contact without disclosing the issue. Do not
post sensitive details to public issues, PRs, logs or CI artifacts.

Include the version, platform, affected operation, fixed error code, expected
behavior and the smallest **invented** reproducer. Omit account details, live
URLs, page exports, certificates, tokens, passwords, cookies, OAuth data,
grades, submissions and course material. If something was exposed, stop the
affected worker and remove public access to the affected artifact. Use the
provider's own session management or support channel to revoke exposed
credentials. Notify the owner privately. Local `close()` only forgets the
SDK's references.

The candidate branch is the current maintenance target. No stable or long-term
support line has been released. Review any mitigation against a synthetic
regression before preparing a replacement candidate.

## Trust boundaries

| Boundary | Protection in this candidate | Responsibility and residual risk |
|---|---|---|
| User and host application | Rust accepts an explicitly supplied, in-memory session. The standalone CLI and wheel have synthetic and replay sources only. No password prompts, token flags, persistence, browser database access or implicit sign-in. | The host authenticates the user through an approved flow. Create a fresh jar per account. Keep it inside the worker. Drop host clones at sign-out. Remote SSO may remain active. |
| Authorization and identity | The public file API denies by default. A host policy must authorize the exact discovered reference. Submissions require explicit opt-in plus per-reference authorization. Earlier references expire on refresh. Ambiguous or restricted items stop. | Verify ownership and current permission outside the parser. Do not grant access based on a filename, server header or key alone. Never approve every live request. Never collect another person's data. |
| Network and redirects | HTTPS, fixed school origin, reviewed read routes, manual redirect checks, no ambient proxy, no transparent response decompression, no automatic HTTP retries by the underlying client. School cookies stay on the school client. | Normal certificate trust still depends on the host environment. The feature-gated Archive transport exposes raw responses and temporary URLs to trusted desktop code. Do not log them. Its separate CDN client carries no school jar. |
| Resource limits | Per-session spacing, concurrency, response deadlines, a redirect cap, bounded GET retries with backoff and server cooldown, HTML, metadata and stream budgets. No automatic retry after a sink sees bytes. | Separate clients do not share a rate limiter. Avoid multiplying clients. Stop on denial or rate limiting. Cancellation is cooperative and a blocking read may take until timeout. Limits do not isolate the parser from all expensive inputs. |
| HTML and local fixtures | Parse metadata and plain text. Exclude hidden and private submission areas, redact recognized authentication labels, omit navigation fields from serialized models. Offline replay never opens a socket or file nominated by the input. | Display data can be private and untrusted. Redaction cannot identify arbitrary secrets. Escape text before rendering, avoid recording models and use only reviewed synthetic fixtures. A credential typed into free text can still be disclosed. |
| File consumers | The public stream checks explicit denials, content disposition, type and lengths. The sink gets at most 64 KiB per call. There is no generic URL downloader or public HLS resolver. | Treat bytes as untrusted. Pick a safe local name, write to a private temporary destination and publish atomically only after success. Remove partial output on error. A receipt digest supports byte comparison and does not establish authenticity. |
| FFI and concurrency | No unsafe Rust in Core. Native calls release the Python lock while Rust works. Fallible operations translate panics to a fixed code. Callback errors are returned to the caller. | Callback exceptions are caller-supplied. Never include secrets in them. Bound callback work, avoid waiting on the same session and keep interpreter shutdown separate from active workers. |
| Build and release | Lockfile, read-only CI jobs, package path remapping, wheel RECORD checks, source and artifact scans, third-party inventory and local checksums. | Scans are heuristic. Review all staged contents and upstream licenses. Unsigned local hashes do not authenticate a release. No publication keys or school credentials belong in tests or CI. |

## Scope of access

No account automation, credential import, attendance, submission writes, DRM
handling, bypass of storage restrictions or bulk access to other people’s data.
The `archive` feature is for trusted desktop integration, including legacy
representation and conditional reads. `loopback-tests` is for development with
invented responses. Keep it disabled in distributed binaries. Neither
feature grants authorization. No live operations run in routine tests.
See [the API contract](docs/API.md) and [release gates](docs/RELEASE.md).
