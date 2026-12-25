"""Assemble or check an unsigned local review bundle. Never contact a registry."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

from artifacts import NOTICE, OUT, ROOT, members, scan, source_hash, validate_name

VERSION = "0.1.0-rc.1"
PY_VERSION = "0.1.0rc1"
PREFIX = f"learnus-sdk-{VERSION}"
SDIST = f"learnus_sdk-{PY_VERSION}.tar.gz"
WHEEL = f"learnus_sdk-{PY_VERSION}-cp310-abi3-"
SOURCE = PREFIX + "-source.tar.gz"
BUNDLE = PREFIX + "-review.zip"
MANIFEST = "CANDIDATE.json"
SUMS = "SHA256SUMS"
PACKAGES = {
    "LICENSE",
    "third-party-notices.zip",
    "learnus-win32-amd64.exe",
    "learnus-win32-amd64.exe.build.json",
    "learnus-linux-x86_64",
    "learnus-linux-x86_64.build.json",
    WHEEL + "win_amd64.whl",
    WHEEL + "manylinux_2_28_x86_64.whl",
    SDIST,
    f"learnus-cli-{VERSION}.crate",
    f"learnus-core-{VERSION}.crate",
}


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=ROOT).decode().strip()


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def inputs(folder: Path, require_mac: bool) -> list[str]:
    names = set()
    for p in folder.iterdir():
        if not p.is_file() or p.is_symlink():
            raise ValueError("Unexpected directory or link in dist")
        validate_name(p.name)
        if p.name not in {SOURCE, MANIFEST, SUMS, BUNDLE}:
            names.add(p.name)
    expected = PACKAGES.copy()
    if require_mac or "learnus-darwin-arm64" in names:
        (apple,) = [
            n
            for n in names
            if re.fullmatch(re.escape(WHEEL) + r"macosx_\d+_\d+_arm64\.whl", n)
        ]
        expected.update(
            {"learnus-darwin-arm64", "learnus-darwin-arm64.build.json", apple}
        )
    if names != expected:
        raise ValueError(
            "Missing or unexpected package. Use a dedicated candidate directory."
        )
    covered = set()
    fingerprints = set()
    for name in sorted(n for n in names if n.endswith(".build.json")):
        info = json.loads((folder / name).read_bytes())
        fingerprints.add(info["source_sha256"])
        digests = info["sha256"]
        if (
            len(digests) != 3
            or SDIST not in digests
            or name.removesuffix(".build.json") not in digests
            or not any(n.endswith(".whl") for n in digests)
            or any(
                n not in expected or sha(folder / n) != value
                for n, value in digests.items()
            )
        ):
            raise ValueError("Incomplete or stale platform build record")
        covered.update(digests)
    if len(fingerprints) != 1 or not all(
        n in covered for n in names if n.endswith(".whl")
    ):
        raise ValueError("Inconsistent platform inputs")
    return sorted(names)


def verify_package(path: Path) -> str | None:
    """Check package sources against the checkout, allowing generated manifests."""
    scan(path)
    if (
        path.name.endswith(".build.json")
        and json.loads(path.read_bytes())["source_sha256"] != source_hash()
    ):
        raise ValueError("SDK source changed after native build")
    if path.name == "LICENSE":
        if path.read_bytes() != (ROOT / "LICENSE").read_bytes():
            raise ValueError("Unexpected license")
    elif path.suffix == ".whl":
        with zipfile.ZipFile(path) as z:
            for module in ("__init__.py", "_native.pyi", "py.typed"):
                if (
                    z.read("learnus/" + module)
                    != (
                        ROOT / "crates/learnus-python/python/learnus" / module
                    ).read_bytes()
                ):
                    raise ValueError("Python layer differs from source")
            metadata = (
                z.read(f"learnus_sdk-{PY_VERSION}.dist-info/METADATA")
                .decode()
                .splitlines()
            )
            if (
                "Name: learnus-sdk" not in metadata
                or f"Version: {PY_VERSION}" not in metadata
                or f"License-File: {NOTICE}" not in metadata
                or "License-Expression: MIT" not in metadata
            ):
                raise ValueError("Wrong wheel metadata")
    elif path.suffix == ".crate" or path.name == SDIST:
        crate = path.name.removesuffix(f"-{VERSION}.crate")
        source = ROOT / "crates" / crate if path.suffix == ".crate" else ROOT
        with tarfile.open(path, "r:gz") as archive:
            data = {}
            for entry in archive:
                if entry.isdir():
                    continue
                prefix, name = entry.name.split("/", 1)
                if prefix != path.name.removesuffix(".crate").removesuffix(".tar.gz"):
                    raise ValueError("Wrong package prefix")
                stream = archive.extractfile(entry)
                if stream is None:
                    raise ValueError("Unreadable package member")
                data[name] = stream.read()
            if data["LICENSE"] != (ROOT / "LICENSE").read_bytes():
                raise ValueError("Wrong source license")
            if (
                path.name == SDIST
                and data.get(NOTICE)
                != (ROOT / "crates/learnus-python" / NOTICE).read_bytes()
            ):
                raise ValueError("Missing or outdated third-party notices in sdist")
            if path.suffix == ".crate":
                for sub in ("src", "fixtures", "tests", "examples"):
                    for file in (source / sub).rglob("*"):
                        if (
                            file.is_file()
                            and data.get(file.relative_to(source).as_posix())
                            != file.read_bytes()
                        ):
                            raise ValueError("Cargo package differs from checkout")
                if data["Cargo.toml.orig"] != (source / "Cargo.toml").read_bytes():
                    raise ValueError("Stale Cargo manifest")
                info = json.loads(data[".cargo_vcs_info.json"])
                rev = str(info["git"]["sha1"])
                if info["git"].get("dirty") or not re.fullmatch("[0-9a-f]{40}", rev):
                    raise ValueError("Unreviewed Cargo revision")
                if git("rev-parse", rev + ":crates") != git("rev-parse", "HEAD:crates"):
                    raise ValueError("Cargo source tree differs from candidate")
                return rev
            for crate in ("learnus-core", "learnus-python"):
                for sub in ("src", "fixtures", "python"):
                    for file in (ROOT / "crates" / crate / sub).rglob("*"):
                        if not file.is_file() or "__pycache__" in file.parts:
                            continue
                        key = file.relative_to(ROOT).as_posix()
                        if sub == "python":
                            key = key.removeprefix("crates/learnus-python/")
                        if data.get(key) != file.read_bytes():
                            raise ValueError("Stale Python source distribution")
    return None


def collect(folder: Path, artifacts: Path) -> None:
    """Merge four reviewed workflow directories, requiring identical duplicate sdists."""
    if list(folder.iterdir()):
        raise ValueError("Collection needs an empty staging directory")
    for label in ("cargo", "windows-latest", "ubuntu-latest", "macos-latest"):
        src = artifacts / ("candidate-" + label)
        for file in src.iterdir():
            if file.is_symlink() or not file.is_file():
                raise ValueError("Unexpected workflow artifact")
            validate_name(file.name)
            dest = folder / file.name
            if dest.exists():
                if file.name != SDIST or sha(file) != sha(dest):
                    raise ValueError("Conflicting workflow artifacts")
            else:
                shutil.copy2(file, dest)


def checksums(folder: Path, names: list[str]) -> bytes:
    return "".join(f"{sha(folder / n)}  {n}\n" for n in sorted(names)).encode()


def assemble(folder: Path, require_mac: bool) -> None:
    if git("status", "--porcelain", "--untracked-files=all"):
        raise ValueError("Review and commit SDK changes first")
    names = inputs(folder, require_mac)
    revisions = {rev for n in names if (rev := verify_package(folder / n))}
    (crate_rev,) = revisions
    source_rev = git("rev-parse", "HEAD")
    with tempfile.TemporaryDirectory(dir=folder.parent) as tmp:
        stage = Path(tmp)
        git(
            "archive",
            "--format=tar.gz",
            "--prefix=Learnus-SDK/",
            "-o",
            str(stage / SOURCE),
            source_rev,
        )
        scan(stage / SOURCE)
        manifest = {
            "format": 1,
            "version": VERSION,
            "python_version": PY_VERSION,
            "source_revision": source_rev,
            "cargo_revision": crate_rev,
            "core_tree": git("rev-parse", "HEAD:crates/learnus-core"),
            "standalone_login": False,
            "signed": False,
            "packages": names,
        }
        (stage / MANIFEST).write_text(
            json.dumps(manifest, indent=2) + "\n", encoding="utf-8", newline="\n"
        )
        for n in names:
            shutil.copy2(folder / n, stage / n)
        files = [*names, SOURCE, MANIFEST]
        (stage / SUMS).write_bytes(checksums(stage, files))
        with zipfile.ZipFile(stage / BUNDLE, "w") as z:
            for name in sorted([*files, SUMS]):
                info = zipfile.ZipInfo(name)
                info.create_system = 3
                executable = name in {"learnus-linux-x86_64", "learnus-darwin-arm64"}
                info.external_attr = (0o100755 if executable else 0o100644) << 16
                z.writestr(
                    info,
                    (stage / name).read_bytes(),
                    compress_type=zipfile.ZIP_DEFLATED,
                )
        scan(stage / BUNDLE)
        check(stage, require_mac)
        for name in (SOURCE, MANIFEST, SUMS, BUNDLE):
            (stage / name).replace(folder / name)
        print("Local review bundle", BUNDLE, sha(folder / BUNDLE))


def check(folder: Path, require_mac: bool) -> None:
    names = inputs(folder, require_mac)
    manifest = json.loads((folder / MANIFEST).read_bytes())
    if (
        manifest["version"] != VERSION
        or manifest["format"] != 1
        or manifest["packages"] != names
        or manifest["signed"] is not False
        or manifest["standalone_login"] is not False
    ):
        raise ValueError("Manifest mismatch")
    entries = [*names, SOURCE, MANIFEST]
    if (folder / SUMS).read_bytes() != checksums(folder, entries):
        raise ValueError("Checksum mismatch")
    if (folder / BUNDLE).exists():
        with zipfile.ZipFile(folder / BUNDLE) as z:
            files = members(z)
        if set(files) != set(entries + [SUMS]) or any(
            data != (folder / n).read_bytes() for n, data in files.items()
        ):
            raise ValueError("Bundle differs from reviewed files")
    print(
        "Verified",
        len(entries),
        "files against local checksums. Review the trusted bundle digest separately.",
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, default=OUT)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--collect", type=Path)
    action.add_argument("--check", action="store_true")
    args = parser.parse_args()
    folder = args.directory.resolve()
    if args.check:
        check(folder, False)
        return
    folder.mkdir(parents=True, exist_ok=True)
    if args.collect:
        collect(folder, args.collect)
    assemble(folder, bool(args.collect))


if __name__ == "__main__":
    main()
