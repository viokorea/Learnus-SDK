# LearnUs SDK 0.1.0rc1 release checks

[PyPI](https://pypi.org/project/learnus-sdk/0.1.0rc1/) · [GitHub prerelease](https://github.com/viokorea/Learnus-SDK/releases/tag/v0.1.0-rc.1) · [SHA256SUMS](SHA256SUMS) · [검증 보고서](../../VERIFICATION.md)

The tag [v0.1.0-rc.1](https://github.com/viokorea/Learnus-SDK/tree/v0.1.0-rc.1)
points to `11e9f6d9ab702e8ea237225a7b3452a6f06a608a`. The last file reached
PyPI at 18:53:32 UTC on 2026-12-25. The GitHub prerelease followed at 18:55:47 UTC.

| Check | Result |
|---|---|
| [SDK checks](https://github.com/viokorea/Learnus-SDK/actions/runs/51828189173) | Five jobs passed, covering Rust, MSRV and the three native wheel targets. |
| [Review](https://github.com/viokorea/Learnus-SDK/actions/runs/51829080316) | Six jobs passed. The three builders produced the same sdist. All wheels passed ABI, content and metadata checks. |
| [Inspection](https://github.com/viokorea/Learnus-SDK/actions/runs/51832034916) | Verified commit, originating review run and Python bundle before publication. |
| [Publication](https://github.com/viokorea/Learnus-SDK/actions/runs/51832138731) | PyPI trusted publishing from `viokorea/Learnus-SDK` using `release.yml` and environment `pypi`. Registry verification and Linux installation passed. |
| Independent download | All three wheels and the sdist from PyPI and GitHub matched the approved SHA-256 values. All four PyPI attestations passed verification with `pypi-attestations 0.0.32`. |

The reviewed Python ZIP had SHA-256
`75a34bc6ae185194f74b2fc07455c9f57d4fac6b9f7bad7dc1fa11f2b209752e`.
Only its four distributions went to PyPI. The digest of the [GitHub checksum file](https://github.com/viokorea/Learnus-SDK/releases/download/v0.1.0-rc.1/SHA256SUMS)
is `a8bde5d524e1ea71bfc03b3075bf177e8555f36af3b12ecbb561e2f5ff80df60`.
GitHub-generated source archives and locally built review packages are separate.

## Python

The release tests used regular CPython 3.10–3.15 on Windows x64 and
manylinux 2.28 x86-64. On [Apple Silicon](https://github.com/viokorea/Learnus-SDK/actions/runs/51829080316/job/160239408369),
the native build job ran the installed wheel, Rust and CLI contracts on
CPython 3.10 and 3.15. These results apply to the SDK. The Archive GUI
still needs a native macOS test.

After publication, clean installs directly from PyPI passed on all six
versions on both Windows and Linux. All 12 environments passed `pip check`,
the example and 36 tests each. This includes one new manifest validation test
in addition to the 35 tests in the published tag.

From a trusted checkout containing this report, run the following command
to fetch the pinned version from PyPI, require a reviewed wheel hash, run
the synthetic example and check dependencies. It creates a disposable
environment without Rust on PATH. No account or school data is needed.

```sh
python scripts/smoke.py --pypi
```

The [read-only installation workflow](https://github.com/viokorea/Learnus-SDK/actions/workflows/check-pypi.yml)
runs this check on hosted machines. After building the corresponding CLI
and Rust contract example, add `--contracts` to include pytest.
For offline installation use `python scripts/smoke.py PATH_TO_WHEEL`.

To check one [PyPI attestation](https://docs.pypi.org/attestations/consuming-attestations/),
use a separate CPython 3.12 environment. Substitute each of the other
filenames from [SHA256SUMS](SHA256SUMS) to check all four.

```sh
python -m pip install pypi-attestations==0.0.32
pypi-attestations verify pypi --repository https://github.com/viokorea/Learnus-SDK pypi:learnus_sdk-0.1.0rc1-cp310-abi3-macosx_11_0_arm64.whl
```

## Rust

An external consumer on Windows resolved this dependency from the public
tag and ran [the Rust example](../../../crates/learnus-core/examples/explore.rs).
Commit the generated `Cargo.lock` in a consuming application and check the
resolved revision against the commit above.

```toml
[dependencies]
learnus-core = { version = "=0.1.0-rc.1", git = "https://github.com/viokorea/Learnus-SDK.git", tag = "v0.1.0-rc.1" }
```

The CLI installed from the same tag returned 24 bytes and SHA-256
`88f668fbb8bd18232178a725c57c8368e1988f40b82e5f1ec5d3269598d3d109`
for `learnus --synthetic --json verify 42:f:20`. Neither crate went to crates.io.
Use the [install instructions](../../../README.md#cli) and
[API reference](../../API.md) for details.
