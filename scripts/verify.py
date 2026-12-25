"""Run the SDK contract suite in a disposable Python environment."""

from __future__ import annotations

import argparse
import os
import platform
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def run(*args: str, extension: bool = False) -> None:
    print("+", *args, flush=True)
    env = {**os.environ, "PYO3_PYTHON": sys.executable, "RUSTDOCFLAGS": "-D warnings"}
    if extension:
        env["PYO3_BUILD_EXTENSION_MODULE"] = "1"
    subprocess.run(args, check=True, cwd=ROOT, env=env)


def core() -> None:
    tree = subprocess.check_output(
        [
            "cargo",
            "tree",
            "--locked",
            "-p",
            "learnus-core",
            "--edges",
            "normal,build",
            "--prefix",
            "none",
        ],
        cwd=ROOT,
        text=True,
    )
    blocked = (
        "tauri",
        "sqlite",
        "rusqlite",
        "ffmpeg",
        "google-drive",
        "rfd",
        "svelte",
        "gtk",
        "wry",
        "webview2",
        "pyo3",
    )
    names = {line.split()[0].lower() for line in tree.splitlines() if line.strip()}
    if any(part in name for name in names for part in blocked):
        raise RuntimeError("GUI, Drive, FFI, media or database dependency in Core")
    print(len(names), "unique Core dependencies including root and build dependencies")
    run("cargo", "build", "--locked", "-p", "learnus-core", "--no-default-features")
    run("cargo", "test", "--locked", "-p", "learnus-core")
    run("cargo", "test", "--locked", "-p", "learnus-core", "--all-features")
    run("cargo", "run", "--locked", "--example", "explore")


def quality() -> None:
    for crate in ("learnus-core", "learnus-python", "learnus-cli"):
        if (ROOT / "LICENSE").read_bytes() != (
            ROOT / "crates" / crate / "LICENSE"
        ).read_bytes():
            raise RuntimeError("Package license differs from project license")
    run("cargo", "fmt", "--all", "--", "--check")
    run(
        "cargo",
        "clippy",
        "--locked",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    )
    # The manylinux image provides extension headers but no libpython archive.
    # The native panic test needs no embedded interpreter. Exercise Python calls
    # through the installed wheel just as the wheel-specific job does.
    run(
        "cargo",
        "test",
        "--locked",
        "--workspace",
        "--all-features",
        extension=sys.platform == "linux",
    )
    run("cargo", "doc", "--locked", "--no-deps", "--workspace")
    paths = ("crates/learnus-python/python", "scripts", "examples", "tests")
    run("ruff", "check", *paths)
    run("ruff", "format", "--check", *paths)
    run(sys.executable, "scripts/artifacts.py", "source")
    run(sys.executable, "scripts/check_docs.py", "--links-only")


def wheel() -> None:
    if sys.prefix == sys.base_prefix:
        raise RuntimeError(
            "Use a disposable virtual environment to install candidate wheels"
        )
    run(
        "cargo",
        "build",
        "--locked",
        "-p",
        "learnus-cli",
        "--bins",
        "-p",
        "learnus-core",
        "--examples",
    )
    run(
        "cargo",
        "test",
        "--locked",
        "-p",
        "learnus-python",
        "--lib",
        extension=sys.platform == "linux",
    )
    run(sys.executable, "scripts/artifacts.py", "build")
    tag = {"win32": "win_amd64", "linux": "manylinux*", "darwin": "macosx*"}[
        sys.platform
    ]
    (wheel,) = (ROOT / "dist").glob(f"*-{tag}.whl")
    if sys.platform == "darwin" and platform.machine() != "arm64":
        raise RuntimeError("Expected Apple Silicon candidate")
    run(sys.executable, "scripts/smoke.py", str(wheel))
    run(sys.executable, "scripts/smoke_index.py")
    run(
        sys.executable,
        "-m",
        "pip",
        "install",
        "--no-deps",
        "--no-index",
        "--force-reinstall",
        str(wheel),
    )
    run(
        sys.executable,
        "-I",
        "-X",
        "utf8",
        "-m",
        "mypy.stubtest",
        "learnus",
        "--allowlist",
        "tests/stubtest-allowlist.txt",
    )
    run(sys.executable, "-I", "-X", "utf8", "-m", "pytest", "-q", "tests")
    run(sys.executable, "scripts/check_docs.py")
    run(
        "mypy",
        "--strict",
        "scripts",
        "tests",
        "examples",
        "crates/learnus-python/python",
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checks", nargs="+", choices=["quality", "core", "wheel"])
    for check in parser.parse_args().checks:
        {"quality": quality, "core": core, "wheel": wheel}[check]()
