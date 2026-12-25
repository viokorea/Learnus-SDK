"""Exercise release policy with synthetic registry and workflow records only."""

from __future__ import annotations

import importlib
import json
import zipfile
from contextlib import nullcontext
from pathlib import Path
from types import ModuleType
from urllib.request import Request

import pytest


@pytest.fixture
def release(monkeypatch: pytest.MonkeyPatch) -> ModuleType:
    monkeypatch.syspath_prepend(str(Path(__file__).resolve().parents[1] / "scripts"))
    return importlib.import_module("index_release")


def test_pypi_install_allows_only_reviewed_wheel_hashes(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    root = Path(__file__).resolve().parents[1]
    monkeypatch.syspath_prepend(str(root / "scripts"))
    smoke = importlib.import_module("smoke")
    sums = tmp_path / "approved.txt"
    lines = [
        "a" * 64 + "  " + smoke.SDIST,
        "b" * 64 + "  " + smoke.WHEEL + "win_amd64.whl",
        "c" * 64 + "  " + smoke.WHEEL + "macosx_11_0_arm64.whl",
        "d" * 64 + "  " + smoke.WHEEL + "manylinux_2_28_x86_64.whl",
    ]
    sums.write_text("\n".join(lines), encoding="ascii")
    record = smoke.published_requirement(sums).split()
    assert record[0] == f"learnus-sdk=={smoke.PY_VERSION}"
    assert len(record) == 4
    for line in lines:
        digest, name = line.split()
        assert (f"--hash=sha256:{digest}" in record) == name.endswith(".whl")
    altered = tmp_path / "SHA256SUMS"
    for invalid in (
        lines[:-1],
        [*lines, lines[-1]],
        [*lines[:-1], lines[-1][1:]],
        [*lines[:-1], lines[-1] + " --extra-index-url"],
    ):
        altered.write_text("\n".join(invalid), encoding="ascii")
        with pytest.raises(ValueError):
            smoke.published_requirement(altered)


def test_run_must_match_successful_manual_review(release: ModuleType) -> None:
    sha = "6" * 40
    run = {
        "event": "workflow_dispatch",
        "path": ".github/workflows/candidates.yml",
        "head_branch": "main",
        "status": "completed",
        "conclusion": "success",
        "head_sha": sha,
        "repository": {"id": 17},
        "head_repository": {"id": 17},
    }
    release.verify_run(run, sha, 17)
    for key, other in {
        "event": "pull_request",
        "path": ".github/workflows/ci.yml",
        "head_branch": "unreviewed",
        "status": "queued",
        "conclusion": "cancelled",
        "head_sha": "7" * 40,
        "repository": {"id": 18},
        "head_repository": {"id": 18},
    }.items():
        with pytest.raises(ValueError):
            release.verify_run({**run, key: other}, sha, 17)


def test_upload_directory_only_contains_reviewed_targets(
    release: ModuleType, tmp_path: Path
) -> None:
    for suffix in ("win_amd64.whl", "manylinux_2_28_x86_64.whl"):
        (tmp_path / (release.WHEEL + suffix)).write_bytes(b"example")
    source = tmp_path / release.SDIST
    source.write_bytes(b"example")
    assert len(release.verify_directory(tmp_path, require_mac=False)) == 3
    with pytest.raises(ValueError):
        release.verify_directory(tmp_path)
    (tmp_path / (release.WHEEL + "macosx_11_0_arm64.whl")).write_bytes(b"example")
    assert len(release.verify_directory(tmp_path)) == 4
    for extra in ("unrelated.tar.gz", "learnus.exe", "other.whl", "SHA256SUMS"):
        file = tmp_path / extra
        file.touch()
        with pytest.raises(ValueError):
            release.verify_directory(tmp_path)
        file.unlink()
    source.unlink()
    with pytest.raises(ValueError):
        release.verify_directory(tmp_path)


def test_bad_digest_rejected_before_any_extraction(
    release: ModuleType, tmp_path: Path
) -> None:
    bundle = tmp_path / release.PY_REVIEW
    bundle.write_bytes(b"not a zip")
    output = tmp_path / "staged"
    with pytest.raises(ValueError, match="digest"):
        release.stage(bundle, "0" * 64, output, require_mac=True)
    assert not output.exists()


def test_python_review_excludes_native_rust_packages(
    release: ModuleType, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Use invented files to exercise only the transport between build jobs."""
    uploads = tmp_path / "input"
    out = tmp_path / "dist"
    fingerprint = "c" * 64
    for runner, (cli, platform) in release.BUILDERS.items():
        folder = uploads / ("candidate-" + runner)
        folder.mkdir(parents=True)
        if runner == "macos-latest":
            platform = "macosx_11_0_arm64"
        wheel = folder / (release.WHEEL + platform + ".whl")
        wheel.write_bytes(b"synthetic wheel data")
        sdist = folder / release.SDIST
        sdist.write_bytes(b"synthetic source distribution")
        record = {
            "source_sha256": fingerprint,
            "sha256": {
                cli: "d" * 64,
                wheel.name: release.sha(wheel),
                sdist.name: release.sha(sdist),
            },
        }
        (folder / (cli + ".build.json")).write_text(
            json.dumps(record), encoding="utf-8"
        )

    monkeypatch.setattr(release, "OUT", out)
    monkeypatch.setattr(
        release, "git", lambda *args: "" if args[0] == "status" else "a" * 40
    )
    monkeypatch.setattr(release, "inspect_history", lambda: None)
    monkeypatch.setattr(release, "source_hash", lambda: fingerprint)
    monkeypatch.setattr(release, "verify_package", lambda path: None)
    extra = folder / "unapproved.crate"
    extra.touch()
    with pytest.raises(ValueError, match="contents"):
        release.collect(uploads)
    extra.unlink()
    original = wheel.read_bytes()
    wheel.write_bytes(b"different")
    with pytest.raises(ValueError, match="differ"):
        release.collect(uploads)
    assert not out.exists()
    wheel.write_bytes(original)
    release.collect(uploads)
    bundle = out / release.PY_REVIEW
    with zipfile.ZipFile(bundle) as z:
        assert len(z.namelist()) == 5
        assert not any(
            n.endswith((".crate", ".exe", ".build.json")) for n in z.namelist()
        )
    dest = tmp_path / "staged"
    release.stage(bundle, release.sha(bundle), dest, require_mac=True)
    assert len(release.verify_directory(dest)) == 4
    monkeypatch.setattr(release, "git", lambda *args: "b" * 40)
    other = tmp_path / "other"
    with pytest.raises(ValueError, match="differs"):
        release.stage(bundle, release.sha(bundle), other, require_mac=True)
    assert not other.exists()


def test_registry_rejects_changed_or_unexpected_artifacts(release: ModuleType) -> None:
    expected = {"module.whl": "7" * 64, "source.tar.gz": "8" * 64}
    items = [
        {
            "filename": name,
            "digests": {"sha256": sha},
            "yanked": False,
            "requires_python": ">=3.10",
        }
        for name, sha in expected.items()
    ]
    key = release.PY_VERSION
    assert release.compare_release({"releases": {key: items}}, expected)
    assert not release.compare_release(None, expected)
    assert not release.compare_release({"releases": {}}, expected)
    assert not release.compare_release({"releases": {key: items[:1]}}, expected)
    for key_name, bad in {
        "digests": {"sha256": "9" * 64},
        "yanked": True,
        "requires_python": ">=3.13",
        "filename": "other.whl",
    }.items():
        edited = [{**items[0], key_name: bad}, items[1]]
        with pytest.raises(ValueError):
            release.compare_release({"releases": {key: edited}}, expected)
    with pytest.raises(ValueError):
        release.compare_release({"releases": {key: [*items, items[0]]}}, expected)


def test_index_uses_only_fixed_https_endpoints(
    release: ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    seen: list[str] = []

    class Response:
        def geturl(self) -> str:
            return seen[-1]

        def read(self, _: int) -> bytes:
            return json.dumps({"info": {"name": "learnus-sdk"}}).encode()

    def fake(request: Request, timeout: int) -> nullcontext[Response]:
        assert timeout == 15
        seen.append(request.full_url)
        return nullcontext(Response())

    monkeypatch.setattr("urllib.request.urlopen", fake)
    for index in ("pypi", "testpypi"):
        assert release.registry(index) == {"info": {"name": "learnus-sdk"}}
    with pytest.raises(KeyError):
        release.registry("unknown")
    assert seen == [
        "https://pypi.org/pypi/learnus-sdk/json",
        "https://test.pypi.org/pypi/learnus-sdk/json",
    ]
