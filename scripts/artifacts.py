"""Build offline candidates, sanitize path dependencies and check package boundaries."""

from __future__ import annotations

import argparse
import base64
import csv
import hashlib
import io
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "dist"
MANIFEST = "crates/learnus-python/Cargo.toml"
NOTICE = "THIRD_PARTY_NOTICES.txt"
FORBIDDEN = re.compile(
    rb"(?i)(?:[a-z]:[/\\]+users[/\\]|/(?:home|Users)/[a-z0-9_-]+/|/root/\.cargo/|path\+file:/"
    rb"|-----BEGIN (?:OPENSSH |RSA |EC )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9]{32,}"
    rb"|github_pat_[0-9a-zA-Z_]{45,}|AIza[A-Za-z0-9_-]{35}|ya29\.[A-Za-z0-9_-]{28,}"
    rb"""|(?:MoodleSession|access_token|refresh_token|client_secret|sesskey)["']?\s*[=:]\s*["']?[a-z0-9_.-]{10,}"""
    rb"""|authorization["']?\s*[=:]\s*["']?(?:bearer|basic)\s+[a-z0-9._+/-]{12,})"""
)
BAD_NAME = re.compile(
    r"(?i)(^|/)(?:\.env(?:\..*)?|\.git|\.work|target|__pycache__|src-tauri|node_modules|desktop)(/|$)|\.(?:pem|p12|sqlite|db|pyc|pdb|key)$"
)
# Apply Windows extraction rules to every component, including on POSIX and
# on CPython versions without the old PureWindowsPath.is_reserved method.
WINDOWS_DEVICE = re.compile(
    r"(?i)(?:CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³])"
)


def validate_name(name: str) -> None:
    path = PurePosixPath(name)
    if (
        not name
        or path.is_absolute()
        or name != path.as_posix()
        or name == "."
        or any(ch in '<>:"\\|?*' for ch in name)
        or any(part.endswith((" ", ".")) for part in path.parts)
        or any(ord(ch) < 32 for ch in name)
        or FORBIDDEN.search(name.encode("utf-8"))
        or any(
            WINDOWS_DEVICE.fullmatch(part.split(".", 1)[0].rstrip(" "))
            for part in path.parts
        )
        or ".." in path.parts
        or BAD_NAME.search(name)
    ):
        raise ValueError("Unexpected or potentially sensitive archive member name")


def validate(name: str, data: bytes) -> None:
    validate_name(name)
    # Never include a matched credential or path in diagnostics.
    if FORBIDDEN.search(data) or FORBIDDEN.search(data.replace(b"\0", b"")):
        raise ValueError(f"Sensitive content or build path: {name}")


def digest(data: bytes) -> str:
    return "sha256=" + base64.urlsafe_b64encode(
        hashlib.sha256(data).digest()
    ).decode().rstrip("=")


def records(files: dict[str, bytes]) -> str:
    (record,) = [x for x in files if x.endswith(".dist-info/RECORD")]
    rows = list(csv.reader(io.StringIO(files[record].decode())))
    if (
        len(rows) != len(files)
        or any(len(row) != 3 for row in rows)
        or {row[0] for row in rows} != set(files)
    ):
        raise ValueError("RECORD membership mismatch")
    for name, value, size in rows:
        expected = (
            ("", "") if name == record else (digest(files[name]), str(len(files[name])))
        )
        if (value, size) != expected:
            raise ValueError(f"RECORD digest mismatch: {name}")
    return record


def members(z: zipfile.ZipFile) -> dict[str, bytes]:
    """Read locally produced regular files and reject conflicting extraction paths."""
    seen = set()
    files = {}
    total = 0
    for member in z.infolist():
        name = member.filename
        validate_name(name)
        total += member.file_size
        if (
            member.is_dir()
            or stat.S_IFMT(member.external_attr >> 16) not in (0, stat.S_IFREG)
            or total > 256 * 1024 * 1024
            or name.casefold() in seen
        ):
            raise ValueError("Duplicate, oversized or non-regular ZIP member")
        seen.add(name.casefold())
        files[name] = z.read(member)
    return files


def sanitize(wheel: Path) -> None:
    """Normalize only local Cargo references in the unsigned CycloneDX document."""
    with zipfile.ZipFile(wheel) as z:
        infos = z.infolist()
        files = members(z)
    record = records(files)
    (bom,) = [n for n in files if n.endswith(".cyclonedx.json")]
    data = re.sub(
        rb"path\+file:///[^\"\n]*?/crates/(learnus-(?:python|core))#",
        rb"urn:learnus:\1:",
        files[bom],
    )
    json.loads(data)
    files[bom] = data
    stream = io.StringIO(newline="")
    writer = csv.writer(stream)
    for name, content in files.items():
        if name != record:
            writer.writerow([name, digest(content), len(content)])
    writer.writerow([record, "", ""])
    files[record] = stream.getvalue().encode()
    records(files)
    tmp = wheel.with_suffix(".tmp")
    with zipfile.ZipFile(tmp, "w") as out:
        for info in infos:
            validate(info.filename, files[info.filename])
            out.writestr(info, files[info.filename])
    tmp.replace(wheel)


def scan(path: Path) -> None:
    if path.suffix in {".whl", ".zip"}:
        with zipfile.ZipFile(path) as archive:
            files = members(archive)
            if path.suffix == ".whl":
                records(files)
                (license_name,) = (
                    n for n in files if n.endswith(".dist-info/licenses/LICENSE")
                )
                if files[license_name] != (ROOT / "LICENSE").read_bytes():
                    raise ValueError("Wheel does not include the project license")
                notice = license_name.removesuffix("LICENSE") + NOTICE
                if (
                    files.get(notice)
                    != (ROOT / "crates/learnus-python" / NOTICE).read_bytes()
                ):
                    raise ValueError("Missing or outdated third-party notices in wheel")
                required = {
                    "learnus/__init__.py",
                    "learnus/_native.pyi",
                    "learnus/py.typed",
                }
                if (
                    not required <= files.keys()
                    or sum(n.endswith((".pyd", ".so")) for n in files) != 1
                ):
                    raise ValueError("Incomplete or unexpected wheel")
            for name, content in files.items():
                validate(name, content)
    elif path.name.endswith((".tar.gz", ".crate")):
        seen = set()
        total = 0
        with tarfile.open(path, "r:gz") as tar:
            for member in tar:
                validate_name(member.name)
                total += member.size
                if member.name.casefold() in seen or total > 256 * 1024 * 1024:
                    raise ValueError("Duplicate or oversized tar member")
                seen.add(member.name.casefold())
                if member.isdir():
                    continue
                if not member.isfile():
                    raise ValueError("Links or special files in tar")
                f = tar.extractfile(member)
                if f is None:
                    raise ValueError("Unreadable tar member")
                validate(member.name, f.read())
    else:
        validate(path.name, path.read_bytes())
    print("Checked", path.name, hashlib.sha256(path.read_bytes()).hexdigest())


def build_env(target_dir: Path) -> dict[str, str]:
    env = os.environ.copy()
    # Rust may embed absolute source paths in diagnostics, even after stripping.
    flags = []
    for path, target in [
        (ROOT, "/src"),
        (Path.home(), "/build-home"),
        (Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")), "/cargo"),
    ]:
        for spelling in sorted({str(path), path.as_posix()}):
            flags.append(f"--remap-path-prefix={spelling}={target}")
    env.pop("RUSTFLAGS", None)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    env["PYO3_PYTHON"] = sys.executable
    env["CARGO_TARGET_DIR"] = str(target_dir)
    return env


def source_hash() -> str:
    """Fingerprint the actual SDK inputs, including fixtures, even outside Git."""
    files = [ROOT / n for n in ("Cargo.lock", "Cargo.toml", "LICENSE")]
    for path in (ROOT / "crates").rglob("*"):
        if set(path.relative_to(ROOT).parts) & {
            "__pycache__",
            "target",
            ".ruff_cache",
            ".mypy_cache",
        }:
            continue
        if path.is_file() and (
            path.name in {"LICENSE", "py.typed", NOTICE}
            or path.suffix in {".rs", ".py", ".pyi", ".toml", ".html", ".json", ".md"}
        ):
            files.append(path)
    value = hashlib.sha256()
    for path in sorted(files, key=lambda f: f.relative_to(ROOT).as_posix()):
        name = path.relative_to(ROOT).as_posix()
        validate_name(name)
        if path.is_symlink() or not path.resolve().is_relative_to(ROOT):
            raise ValueError("Unexpected source link")
        value.update(
            name.encode("utf8") + b"\0" + hashlib.sha256(path.read_bytes()).digest()
        )
    return value.hexdigest()


def build() -> None:
    env = build_env(ROOT / "target")
    OUT.mkdir(exist_ok=True)
    fingerprint = source_hash()

    def run(*args: str) -> None:
        subprocess.run(args, cwd=ROOT, env=env, check=True)

    import tempfile

    with tempfile.TemporaryDirectory(dir=OUT) as stage:
        run(
            "maturin",
            "build",
            "--release",
            "--locked",
            "-m",
            MANIFEST,
            "-i",
            sys.executable,
            "--out",
            stage,
        )
        run("maturin", "sdist", "-m", MANIFEST, "--out", stage)
        run("cargo", "build", "--locked", "--release", "-p", "learnus-cli")
        suffix = ".exe" if os.name == "nt" else ""
        binary = ROOT / "target" / "release" / ("learnus" + suffix)
        name = f"learnus-{sys.platform}-{platform.machine().lower()}{suffix}"
        shutil.copy2(binary, Path(stage) / name)
        (wheel,) = Path(stage).glob("*.whl")
        sanitize(wheel)
        if source_hash() != fingerprint:
            raise ValueError("SDK inputs changed during build")
        info = {
            "source_sha256": fingerprint,
            "python": platform.python_version(),
            "rustc": subprocess.check_output(["rustc", "-V"], text=True).strip(),
            "sha256": {
                p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                for p in Path(stage).iterdir()
            },
        }
        (Path(stage) / (name + ".build.json")).write_text(
            json.dumps(info, sort_keys=True, indent=2) + "\n",
            encoding="utf-8",
            newline="\n",
        )
        for item in Path(stage).iterdir():
            scan(item)
        for item in Path(stage).iterdir():
            item.replace(OUT / item.name)


def source_names(root: Path) -> list[str]:
    if (root / ".git").exists():
        return [
            name
            for name in subprocess.check_output(["git", "ls-files", "-z"], cwd=root)
            .decode()
            .split("\0")
            if name
        ]
    # A release snapshot contains no repository metadata. Walk only that
    # snapshot and skip local build products created by the verification jobs.
    names: list[str] = []
    caches = {"__pycache__", ".mypy_cache", ".ruff_cache", ".pytest_cache"}
    for path, dirs, files in os.walk(root):
        folder = Path(path)
        for name in list(dirs):
            if (folder / name).is_symlink():
                raise ValueError("Unexpected source directory link")
            if name in caches or (
                folder == root and name in {"dist", "target", ".venv", ".work"}
            ):
                dirs.remove(name)
        names.extend((folder / file).relative_to(root).as_posix() for file in files)
    return sorted(names)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["build", "sanitize", "scan", "source"])
    parser.add_argument("paths", type=Path, nargs="*")
    args = parser.parse_args()
    if args.action == "build":
        build()
    elif args.action == "source":
        names = source_names(ROOT)
        if not {"Cargo.toml", "Cargo.lock", "LICENSE", MANIFEST} <= set(names):
            raise ValueError("Incomplete SDK source tree")
        for name in names:
            source = ROOT / name
            if source.is_symlink() or not source.resolve().is_relative_to(ROOT):
                raise ValueError("Unexpected source link")
            validate(name, source.read_bytes())
        print("Source files checked", len(names))
    else:
        if not args.paths:
            parser.error("Supply candidate paths")
        for path in args.paths:
            if args.action == "sanitize":
                sanitize(path)
            scan(path)


if __name__ == "__main__":
    main()
