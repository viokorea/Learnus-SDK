# Building and reviewing a candidate

[Python 0.1.0rc1](https://pypi.org/project/learnus-sdk/0.1.0rc1/) was published
from [v0.1.0-rc.1](https://github.com/viokorea/Learnus-SDK/releases/tag/v0.1.0-rc.1).
See the [release checks and SHA-256 values](evidence/0.1.0rc1/README.md).
The unsigned local review ZIP is separate from the published Python files.
Core and the CLI can be packaged locally with publication disabled.
The extension crate is an internal wheel build input. The shell examples
perform local checks. The rehearsal uses an isolated local server. The final
section describes a manual registry operation requiring explicit approval.

## Prepare the same SDK revision on each host

Use a clean SDK checkout with LF files, separate from the private app.
Follow [the development setup](../CONTRIBUTING.md). The tested tools were
Rust 1.100.1, maturin 1.17.0, regular CPython 3.10 on x64 and Apple Silicon,
and Docker for the Linux image. Use an empty `dist` directory per candidate. Save older review bundles
outside the working directory. Do not combine SDK versions.

For the Windows or native Apple Silicon wheel in a disposable venv run

```sh
python -m pip install -r requirements-dev.txt
python scripts/verify.py quality core wheel
python -m pip download --only-binary=:all: --dest .work/build-tools -r requirements-build.txt
python scripts/rebuild.py --build-tools .work/build-tools
python scripts/rust_packages.py
python scripts/notices.py --check --verify-sources
cargo audit
```

The verification job checks dependencies, compiles Core independently, tests
the default and full Core features, builds the CLI, packages the extension,
installs a wheel without build tools on PATH and compares the real CLI,
Rust example and installed wheel. It executes the README snippets. The
standalone sdist check creates a new Cargo target, runs pip with an isolated
build environment using only the downloaded tools, then installs and runs the
rebuilt wheel. The short form `python scripts/rebuild.py` uses the current
environment's installed maturin. Use the isolated build for release review.
For another regular CPython interpreter, use that interpreter to run
`python scripts/smoke.py --contracts PATH_TO_WHEEL`. This checks the installed
wheel, release CLI and compiled Rust contract example. It requests pytest
from the package index only after the offline installation check.

The Rust package check installs the real CLI into a temporary prefix and
builds an external project against the unpacked Core crate. A command-scoped
Cargo patch resolves the exact, unpublished Core for CLI package verification.
This does not test installation from a registry. Use `cargo install --locked
--path crates/learnus-cli` from the reviewed checkout before publication.

## Linux x86-64

Use a separate clean checkout or an isolated copy of the tracked tree. Docker
may write its build outputs as root inside a mounted Linux working tree.
Start in that checkout using a POSIX shell.

```sh
image=quay.io/pypa/manylinux_2_28_x86_64@sha256:bebc4d849e2a03ded5255f6ab2bc20accf34e892eb2f2e5d9d8341acf8836058
docker run --rm -v "$PWD:/sdk" -w /sdk "$image" bash scripts/manylinux.sh
docker run --rm --network none -w /sdk \
  -v "$PWD/dist:/sdk/dist:ro" -v "$PWD/scripts:/sdk/scripts:ro" \
  -v "$PWD/examples:/sdk/examples:ro" "$image" bash scripts/clean-linux.sh
```

The first step obtains toolchains and dependencies. The second checks for a
Rust-free environment and runs only the local wheel, examples and Linux CLI
on regular CPython 3.10 through 3.15. No school credentials are needed.

## Assemble and verify

Use one trusted, clean Git checkout with the same sources as the builders.
Copy both platform CLIs, their `.build.json` records, both wheels, the shared
sdist, the two `.crate` files, `LICENSE` and `third-party-notices.zip` to
`dist/`. A native Apple Silicon wheel, CLI and record are optional for local
Windows/Linux review. Never rename or fabricate a missing build.
The source tree used by Cargo must be available in the SDK's Git history.

```sh
python scripts/bench_report.py
python scripts/finalize.py
python scripts/finalize.py --check
python scripts/review.py --history
python scripts/check_bundle.py --with-rust
```

Use a full SDK checkout for `--history`. The review scans paths, unique file
contents and commit messages reachable from HEAD with the same patterns as
the artifact check. It does not review Git author identities, unrelated refs
or any material outside that history. Review those separately if sharing the
repository. The script also compares every file in the tarball with its Git
blob and checks that each missing or altered bundle member causes failure.
It uses disposable copies for these tests.

In a separate regular CPython 3.12 venv run these metadata, package layout
and limited Python ABI checks. The following uses a POSIX shell for glob
expansion. On Windows supply individual paths to the same commands.

```sh
python -m pip install --only-binary=:all: -r requirements-review.txt
twine check --strict dist/learnus_sdk-*.whl dist/learnus_sdk-*.tar.gz
check-wheel-contents dist/*.whl
abi3audit --strict -v dist/*.whl
```

The Linux build additionally runs `auditwheel show`. Confirm the reported
platform tag and external dependencies before adding a new target.

- `scripts/artifacts.py` checks local package boundaries, duplicate members,
  unsafe names and links, recognized credentials and build paths, wheel
  metadata and RECORD hashes. The build remaps local Rust paths, normalizes
  local path references in the unsigned CycloneDX metadata and regenerates
  RECORD. Check every package again after any external signing step.
- `scripts/finalize.py` checks the expected set, host build input and artifact
  hashes, Python source and type files, the sdist inputs and packaged Rust
  trees. It refuses an uncommitted SDK checkout. It creates a tracked-files-only
  `learnus-sdk-0.1.0-rc.1-source.tar.gz`, `CANDIDATE.json`, `SHA256SUMS` and
  `learnus-sdk-0.1.0-rc.1-review.zip`. The ZIP contains the other files.
- Compare the ZIP SHA-256 with a digest received from a trusted channel.
  For extracted contents, run `sha256sum -c SHA256SUMS` on Linux, or run
  `python scripts/finalize.py --check --directory PATH_TO_EXTRACTED_FILES`
  from the matching SDK source checkout. Extract the source tarball into a
  **separate** empty directory. Its root folder is `Learnus-SDK`. To use the
  [quickstart](../README.md), place the extracted review files in `dist`
  under that source root. On Linux set the executable bit on the CLI if a
  transfer or ZIP program dropped it.
- The recorded hashes detect accidental changes. They do not establish who
  created the binaries. Identical source and notice archives were observed on
  the two tested hosts. Wheel metadata and native output may vary across builds.
  No bit-identical binary or signing guarantee is made.

`scripts/check_bundle.py` extracts a trusted, locally built review ZIP into a
temporary folder, checks the snapshot outside Git, installs with a local-only
pip command and runs the CLI and Python example. With `--with-rust` it also
builds Core with an empty target and runs the documentation examples. This
requires a populated Cargo dependency cache. For independent review supply
`--bundle PATH --sha256 EXPECTED_DIGEST` from a trusted checkout. Never run
untrusted binary or source material just to inspect its metadata.

## CI and release gates

[Checks](../.github/workflows/ci.yml) run with read-only repository permissions
and no persistent checkout credentials. Rust/MSRV, native wheels, manylinux,
offline smoke, audit, formatting, type checks and package scans run on
synthetic data. Ordinary pushes and pull requests do not upload review
artifacts. Only an authorized manual dispatch of [candidate review](../.github/workflows/candidates.yml)
requests temporary CI build artifacts. It requires all three target builds, identical
shared sdists and a separate `release-review` environment step. Each builder
uploads only its wheel, sdist and build record. Cargo packages and CLI
executables stay on the build host. The review job checks the records against
the tracked build inputs and assembles a Python-only ZIP with a manifest.
The larger local SDK review ZIP cannot be substituted for this ZIP. Configure
required reviewers and access control on the host before enabling that workflow.
An environment name alone cannot enforce a reviewer. The [first hosted review](https://github.com/viokorea/Learnus-SDK/actions/runs/51829080316)
used an owner review and main-only deployments.

Before any public or registry action, the owner and maintainer should

1. Inspect the final source snapshot, history selected for sharing, wheel and
   sdist contents, private app boundary, public reporting channel and school
   usage statement. The owner selected MIT for SDK code and confirmed the
   rights to the extracted code. Keep personal-backup guidance attached to
   authorized school material.
2. Review [the dependency inventory](THIRD_PARTY.md), nested vendor notices,
   license choices, applicable exceptions and source availability. The archive
   includes the MPL text for `selectors`, whose registry package lacks a
   top-level license file. Preserve notices alongside binaries.
   `--verify-sources` downloads the unchanged MPL components referenced by
   the notices from crates.io and compares them with `Cargo.lock`. Omit it
   for an offline inventory check. Review the [MPL distribution guidance](https://www.mozilla.org/en-US/MPL/2.0/FAQ/)
   again if the dependency set or source changes.
3. Recheck the intended names and registry ownership immediately before
   publishing. The candidate names are `learnus-core` and `learnus-cli` on
   crates.io and `learnus-sdk` on PyPI. The Python import name is `learnus`.
   Registry lookups do not reserve a name. Confirm the intended repository
   URL and control of the destination.
4. Run the hosted checks and native Mac tests or explicitly scope the release
   to verified targets. Record any new verification gaps. Keep standalone
   authentication unavailable until an approved handoff is independently
   demonstrated. A release decision cannot grant school access.
5. Obtain explicit owner approval for each external destination and action,
   including repository visibility changes, tags, TestPyPI, PyPI, crates.io,
   binary uploads or signing. Use reviewed, separate publishing credentials
   outside ordinary CI. Only an authorized release change may enable registry
   publication of Core and the CLI. Publish Core first, then verify normal
   registry resolution before considering the CLI. Keep the binding crate
   internal. If approval is withheld, the review bundle is the stopping point.

If a local candidate fails, quarantine the affected artifacts, correct the
source or build scripts, verify again and assemble a fresh bundle. For a
later published incident, follow the owner's registry-specific incident
process and issue a new version. Never silently reuse a published version.
See [desktop rollback](MIGRATION.md) for application recovery.

## First Python release

**The first upload is complete.** The workflow deliberately stops if the
project already exists. Do not repeat the pending publisher setup or try to
upload this version again. For a future version, first review project ownership,
the existing trusted publisher and its environment protection. A separate
change must check that the new version is unused on the owned project while
keeping the review, approval and artifact checks below.

The owner must first approve the repository, destination, package name and
version. A PyPI release makes the source distribution and wheels public.
TestPyPI is also public. Its account and authorization are separate. The
[publication workflow](../.github/workflows/release.yml) is manual. It
defaults to `inspect`. No push, pull request, tag or candidate build triggers an
upload to a package registry. The workflow is restricted to the main branch
of the original SDK repository by its immutable repository ID.

### Validate locally

Use the same clean source checkout as the reviewed bundle. Supply its SHA-256
from a trusted channel and a **new**, empty destination path. The commands
below use POSIX shell variables. The second command serves only candidate
wheels to pip on loopback, selects a wheel by version and platform, checks
the hash and runs the installed example.

```sh
python scripts/index_release.py stage dist/*-review.zip .work/local-python \
  --local-review --sha256 "$REVIEWED_SHA256"
python scripts/smoke_index.py
```

`--local-review` allows a two-platform inspection, never a CI upload.
Only the three native wheels and shared sdist reach the publishing job.
The staged distributions must match the approved Python bundle, source
commit, build inputs, version, metadata, notices and build records. The SDK's
MIT text and dependency notices ship in the wheel's `dist-info/licenses`
directory. Run `python scripts/notices.py` after a dependency update and
commit both generated files. Use `--check` to reject drift.

### Optional isolated upload rehearsal

Use the `image` variable from the Linux section and the previously reviewed
`.work/local-python` output. The first container downloads packaging tools
into a dedicated cache. The second has no external network, sees only the
reviewed artifacts, test tools, examples and scripts, and is removed on exit.
It runs a temporary loopback server with no upstream fallback. Twine uses
dummy local values. No account or registry credentials are necessary.

```sh
mkdir -p .work/rehearsal-tools
docker run --rm -v "$PWD/.work/rehearsal-tools:/tools" "$image" \
  /opt/python/cp312-cp312/bin/python -m pip download --only-binary=:all: \
  --dest /tools pypiserver==2.4.3 twine==7.0.0
docker run --rm --network none --cap-drop ALL --security-opt no-new-privileges \
  -w /sdk -v "$PWD/.work/rehearsal-tools:/tools:ro" \
  -v "$PWD/.work/local-python:/review:ro" -v "$PWD/scripts:/sdk/scripts:ro" \
  -v "$PWD/examples:/sdk/examples:ro" "$image" bash scripts/rehearse_index.sh
```

The [rehearsal](../scripts/rehearse_index.sh) compares each file after upload
and installs the Linux wheel by name, version and hash into a second venv.
PyPI account access, naming, identity, attestations and acceptance must be
verified separately on the approved registry.

### Configure the trusted publisher

Use the [PyPI pending publisher setup](https://docs.pypi.org/trusted-publishers/creating-a-project-through-oidc/)
under the intended owner's [Publishing settings](https://pypi.org/manage/account/publishing/).
For a separately approved staging release use [TestPyPI settings](https://test.pypi.org/manage/account/publishing/).
Configure only the selected registry. Pending publishers do not reserve a name.

| Field | PyPI | TestPyPI |
|---|---|---|
| Project | `learnus-sdk` | `learnus-sdk` |
| Owner | `viokorea` | `viokorea` |
| Repository | `Learnus-SDK` | `Learnus-SDK` |
| Workflow filename | `release.yml` | `release.yml` |
| Environment | `pypi` | `testpypi` |

Protect the main branch and matching GitHub environment, restrict deployments
to main and enable owner review. Limit who can change the workflow. Follow the
[PyPI security model](https://docs.pypi.org/trusted-publishers/security-model/).
The isolated upload job has OIDC permission and downloads only the already
checked artifact. No source checkout, package build or persistent API token
is needed in that job.

### Review, inspect and publish

1. Run **Review SDK candidate** on main. Inspect the logs, approved SHA-256,
   downloaded `*-python-review.zip` and all distributions. Verify the exact commit. Take the
   numeric run ID from the run URL.
2. Run **Publish reviewed Python packages** on the same main commit, with
   that run ID, the reviewed ZIP digest and `inspect`. Inspect the hash list.
   If any input changes, obtain a fresh review. Only a successful dispatch
   of the candidate workflow in the original repository is accepted.
3. Only after explicit approval, dispatch again with the same inputs and
   the authorized registry. Verify the environment approval request and
   [publisher identity](https://docs.pypi.org/trusted-publishers/using-a-publisher/).
   This initial-release workflow stops if a project is already registered.
   On a partial upload, inspect project ownership and each uploaded file before
   deciding recovery. There is no unconditional retry or skip-existing mode.
4. The read-only verification job compares every registered SHA-256, filename,
   Python requirement and withdrawal flag. It installs from the chosen registry
   using the approved Linux wheel digest and executes the example. Preserve
   its result and the reviewed digest. Manually verify other target platforms
   with the matching hash before declaring broader support.

After release, commit the reviewed manifest as `docs/evidence/VERSION/SHA256SUMS`
with the Python version in the path. Run `python scripts/smoke.py --pypi` from
this checkout or dispatch [Check published wheels](../.github/workflows/check-pypi.yml).
This read-only check needs no publishing permissions. It installs by exact
version and SHA-256, rejects source builds and runs the example in a fresh venv.

This workflow does not publish Rust crates, create GitHub releases, change
repository visibility or transfer Archive data.
