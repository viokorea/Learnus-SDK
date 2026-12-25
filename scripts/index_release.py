"""Prepare a verified Python-only upload directory or check a published release.

No credentials and no uploads. Network reads require an explicit index name.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import tempfile
import time
import urllib.error
import urllib.request
import zipfile
from pathlib import Path
from typing import Any

from artifacts import OUT, members, scan, source_hash
from finalize import (
    BUNDLE,
    MANIFEST,
    PY_VERSION,
    SDIST,
    SOURCE,
    WHEEL,
    check,
    git,
    inputs,
    sha,
    verify_package,
)
from review import compare_snapshot, inspect_history

PROJECT = "learnus-sdk"
PY_REVIEW = f"{PROJECT}-{PY_VERSION}-python-review.zip"
INDEX = {"pypi": "https://pypi.org", "testpypi": "https://test.pypi.org"}
BUILDERS = {
    "windows-latest": ("learnus-win32-amd64.exe", r"win_amd64"),
    "ubuntu-latest": ("learnus-linux-x86_64", r"manylinux_2_28_x86_64"),
    "macos-latest": ("learnus-darwin-arm64", r"macosx_\d+_\d+_arm64"),
}


def verify_run(run: dict[str, Any], commit: str, repository_id: int) -> None:
    """Bind a manual dispatch to a successful, trusted review of this exact commit."""
    if (
        run.get("path") != ".github/workflows/candidates.yml"
        or run.get("head_branch") != "main"
        or run.get("event") != "workflow_dispatch"
        or run.get("status") != "completed"
        or run.get("conclusion") != "success"
        or run.get("head_sha") != commit
        or run.get("repository", {}).get("id") != repository_id
        or run.get("head_repository", {}).get("id") != repository_id
    ):
        raise ValueError("Expected a successful review from this repository and commit")


def verify_directory(directory: Path, *, require_mac: bool = True) -> dict[str, str]:
    hashes = {}
    for file in directory.iterdir():
        if file.is_symlink() or not file.is_file():
            raise ValueError("Unexpected link or directory in Python distributions")
        hashes[file.name] = sha(file)
    required = {WHEEL + "win_amd64.whl", WHEEL + "manylinux_2_28_x86_64.whl", SDIST}
    extra = set(hashes) - required
    if (
        not required <= hashes.keys()
        or len(extra) > 1
        or (require_mac and not extra)
        or any(
            not re.fullmatch(re.escape(WHEEL) + r"macosx_\d+_\d+_arm64\.whl", name)
            for name in extra
        )
    ):
        raise ValueError("Incorrect Python artifact names or platform set")
    return hashes


def collect_wheels(artifacts: Path, folder: Path, fingerprint: str) -> None:
    """Import only the Python distributions from the native build jobs."""
    if {p.name for p in artifacts.iterdir()} != {"candidate-" + os for os in BUILDERS}:
        raise ValueError("Expected exactly three native builders")
    for builder, (cli, platform) in BUILDERS.items():
        src = artifacts / ("candidate-" + builder)
        if src.is_symlink() or not src.is_dir():
            raise ValueError("Unexpected builder directory")
        record = src / (cli + ".build.json")
        (wheel,) = src.glob("*.whl")
        sdist = src / SDIST
        if (
            set(src.iterdir()) != {record, wheel, sdist}
            or any(p.is_symlink() or not p.is_file() for p in (record, wheel, sdist))
            or not re.fullmatch(re.escape(WHEEL) + platform + r"\.whl", wheel.name)
        ):
            raise ValueError("Unexpected native job contents")
        info = json.loads(record.read_bytes())
        digests = info["sha256"]
        if (
            info["source_sha256"] != fingerprint
            or set(digests) != {wheel.name, SDIST, cli}
            or digests[wheel.name] != sha(wheel)
            or digests[SDIST] != sha(sdist)
        ):
            raise ValueError("Native build inputs or outputs differ")
        if (folder / SDIST).exists():
            if sha(folder / SDIST) != digests[SDIST]:
                raise ValueError(
                    "Native builds produced different source distributions"
                )
        else:
            shutil.copyfile(sdist, folder / SDIST)
        shutil.copyfile(wheel, folder / wheel.name)


def python_manifest(packages: Path) -> bytes:
    hashes = verify_directory(packages)
    for name in hashes:
        verify_package(packages / name)
    manifest = {
        "source_revision": git("rev-parse", "HEAD"),
        "core_tree": git("rev-parse", "HEAD:crates/learnus-core"),
        "source_sha256": source_hash(),
        "python_version": PY_VERSION,
        "sha256": hashes,
        "standalone_login": False,
        "signed": False,
    }
    return (json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode()


def collect(artifacts: Path) -> None:
    """Prepare the public Python review without exporting CLI or Cargo packages."""
    if OUT.exists() or git("status", "--porcelain", "--untracked-files=all"):
        raise ValueError("Use a clean checkout without dist")
    inspect_history()
    with tempfile.TemporaryDirectory(dir=OUT.parent) as tmp:
        folder = Path(tmp) / "dist"
        folder.mkdir()
        collect_wheels(artifacts, folder, source_hash())
        manifest = python_manifest(folder)
        files = sorted(folder.iterdir())
        bundle = folder / PY_REVIEW
        with zipfile.ZipFile(bundle, "x") as z:
            for path in files:
                z.writestr(zipfile.ZipInfo(path.name), path.read_bytes())
            z.writestr(zipfile.ZipInfo(MANIFEST), manifest)
        scan(bundle)
        folder.rename(OUT)
    print(PY_REVIEW, sha(OUT / PY_REVIEW))


def stage(bundle: Path, expected: str, output: Path, *, require_mac: bool) -> None:
    if (
        bundle.name != (PY_REVIEW if require_mac else BUNDLE)
        or bundle.is_symlink()
        or not re.fullmatch("[0-9a-fA-F]{64}", expected)
        or sha(bundle) != expected.lower()
    ):
        raise ValueError("Unexpected candidate file or digest")
    if output.exists() or output.is_symlink():
        raise ValueError("Use a new staging directory")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temporary:
        packages = Path(temporary) / "files"
        packages.mkdir()
        with zipfile.ZipFile(bundle) as z:
            for name, data in members(z).items():
                if Path(name).name != name:
                    raise ValueError("Expected a flat review bundle")
                (packages / name).write_bytes(data)
        if require_mac:
            review = packages / MANIFEST
            manifest_bytes = review.read_bytes()
            review.unlink()
            if manifest_bytes != python_manifest(packages):
                raise ValueError("Review differs from the checked-out Python build")
            hashes = verify_directory(packages)
            packages.rename(output)
            print(json.dumps(hashes, indent=2, sort_keys=True))
            return
        check(packages, require_mac)
        manifest = json.loads((packages / MANIFEST).read_bytes())
        if manifest.get("python_version") != PY_VERSION:
            raise ValueError("Unexpected candidate version")
        scan(packages / SOURCE)
        compare_snapshot(packages)
        names = inputs(packages, require_mac)
        for name in names:
            revision = verify_package(packages / name)
            if revision and revision != manifest["cargo_revision"]:
                raise ValueError("Inconsistent Cargo revision")
        subset = Path(temporary) / "packages"
        subset.mkdir()
        for name in names:
            if name == SDIST or name.endswith(".whl"):
                shutil.copyfile(packages / name, subset / name)
        hashes = verify_directory(subset, require_mac=require_mac)
        subset.rename(output)
        print(json.dumps(hashes, indent=2, sort_keys=True))


def registry(index: str) -> dict[str, Any] | None:
    """Read the project record. Fail closed on unexpected redirects and errors."""
    url = INDEX[index] + "/pypi/" + PROJECT + "/json"
    request = urllib.request.Request(
        url,
        headers={
            "Accept": "application/json",
            "User-Agent": "LearnUs-SDK-release-review",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=15) as response:
            if response.geturl() != url:
                raise ValueError("Unexpected registry redirect")
            payload = response.read(4 * 1024 * 1024 + 1)
    except urllib.error.HTTPError as exc:
        if exc.code == 404 and exc.geturl() == url:
            return None
        raise
    if len(payload) > 4 * 1024 * 1024:
        raise ValueError("Registry response is too large")
    result: dict[str, Any] = json.loads(payload)
    if result["info"]["name"] != PROJECT:
        raise ValueError("Unexpected distribution name")
    return result


def compare_release(project: dict[str, Any] | None, expected: dict[str, str]) -> bool:
    if project is None:
        return False
    files = project["releases"].get(PY_VERSION, [])
    actual = {}
    for entry in files:
        name = entry["filename"]
        digest = entry["digests"]["sha256"]
        if (
            name in actual
            or expected.get(name) != digest
            or entry["yanked"]
            or entry["requires_python"] != ">=3.10"
        ):
            raise ValueError("Unexpected, changed or yanked registry artifact")
        actual[name] = digest
    return actual == expected


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    sub.add_parser("collect").add_argument("artifacts", type=Path)
    stage_parser = sub.add_parser("stage")
    stage_parser.add_argument("bundle", type=Path)
    stage_parser.add_argument("directory", type=Path)
    stage_parser.add_argument("--sha256", required=True)
    stage_parser.add_argument("--local-review", action="store_true")
    stage_parser.add_argument("--run", type=Path)
    stage_parser.add_argument("--repository-id", type=int)
    for command in ("available", "verify"):
        arg = sub.add_parser(command)
        arg.add_argument("index", choices=INDEX)
        if command == "verify":
            arg.add_argument("directory", type=Path)
    args = parser.parse_args()
    if args.action == "collect":
        collect(args.artifacts)
    elif args.action == "stage":
        if args.local_review:
            if args.run or args.repository_id:
                parser.error("Local inspection cannot authorize CI publication")
        elif args.run and args.repository_id:
            verify_run(
                json.loads(args.run.read_bytes()),
                git("rev-parse", "HEAD"),
                args.repository_id,
            )
        else:
            parser.error("Supply both review metadata and repository ID")
        stage(
            args.bundle, args.sha256, args.directory, require_mac=not args.local_review
        )
    elif args.action == "available":
        if registry(args.index) is not None:
            raise ValueError(
                "Initial publish blocked. Review existing project and owner."
            )
        print("No registered project found. This does not reserve a name.")
    else:
        expected = verify_directory(args.directory)
        for attempt in range(12):
            if attempt:
                time.sleep(10)
            if compare_release(registry(args.index), expected):
                print(
                    len(expected),
                    "registered files match their reviewed SHA-256 digests",
                )
                return
        raise ValueError("Registry has not returned the complete reviewed release")


if __name__ == "__main__":
    main()
