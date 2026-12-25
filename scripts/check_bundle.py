"""Smoke a trusted, locally built review ZIP as an independent consumer."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile
import venv
import zipfile
from pathlib import Path

from artifacts import OUT, members, scan
from finalize import BUNDLE, PY_VERSION, SOURCE, check, sha


def smoke(bundle: Path, with_rust: bool, digest: str | None) -> None:
    if digest is not None and digest.lower() != sha(bundle):
        raise ValueError("Unexpected review bundle digest")
    with tempfile.TemporaryDirectory(prefix="learnus-review-") as tmp:
        root = Path(tmp).resolve()
        packages = root / "packages"
        packages.mkdir()
        with zipfile.ZipFile(bundle) as z:
            for name, data in members(z).items():
                if Path(name).name != name:
                    raise ValueError("Unexpected bundle layout")
                (packages / name).write_bytes(data)
        check(packages, False)
        snapshot = packages / SOURCE
        scan(snapshot)
        with tarfile.open(snapshot, "r:gz") as tar:
            for member in tar:
                if member.isdir():
                    continue
                dest = root / member.name
                if not member.isfile() or not dest.resolve().is_relative_to(
                    root / "Learnus-SDK"
                ):
                    raise ValueError("Unexpected SDK snapshot member")
                dest.parent.mkdir(exist_ok=True, parents=True)
                stream = tar.extractfile(member)
                if stream is None:
                    raise ValueError("Unreadable SDK member")
                with dest.open("xb") as file:
                    shutil.copyfileobj(stream, file)
        project = root / "Learnus-SDK"
        if (project / ".git").exists():
            raise ValueError("Snapshot contains history")
        copied = project / "dist"
        shutil.copytree(packages, copied)
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.upper().startswith(
                ("LEARNUS_", "PYO3_", "PIP_", "PYTHON", "CARGO_TARGET_DIR")
            )
        }
        env.update(CARGO_NET_OFFLINE="true", PIP_NO_INDEX="1")

        def run(*args: str) -> None:
            subprocess.run(args, cwd=project, env=env, check=True)

        run(sys.executable, "-I", "-X", "utf8", "-m", "compileall", "-q", "scripts")
        run(sys.executable, "scripts/artifacts.py", "source")
        run(sys.executable, "scripts/finalize.py", "--check")
        run(sys.executable, "scripts/bench_report.py")
        suffix = ".exe" if os.name == "nt" else ""
        cli = copied / f"learnus-{sys.platform}-{platform.machine().lower()}{suffix}"
        cli.chmod(0o700)
        receipt = json.loads(
            subprocess.check_output(
                [str(cli), "--synthetic", "--json", "verify", "42:f:20"],
                cwd=project,
                env=env,
            )
        )
        if receipt != {
            "bytes": 24,
            "sha256": hashlib.sha256(b"Synthetic LearnUs file.\n").hexdigest(),
        }:
            raise ValueError("Wrong receipt")
        tools = root / "consumer"
        venv.EnvBuilder(with_pip=True).create(tools)
        py = str(tools / ("Scripts/python.exe" if os.name == "nt" else "bin/python"))
        run(
            py,
            "-I",
            "-m",
            "pip",
            "install",
            "--disable-pip-version-check",
            "--no-index",
            "--no-deps",
            "--only-binary=:all:",
            "--find-links",
            "dist",
            f"learnus-sdk=={PY_VERSION}",
        )
        run(py, "-I", "-X", "utf8", "examples/explore.py")
        if with_rust:
            run(
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "learnus-core",
                "--all-features",
            )
            run(py, "scripts/check_docs.py")
        else:
            run(py, "scripts/check_docs.py", "--links-only")
        print("Independent snapshot, wheel and native CLI verified", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", type=Path, default=OUT / BUNDLE)
    parser.add_argument(
        "--sha256", help="Expected SHA-256 supplied via a trusted channel"
    )
    parser.add_argument(
        "--with-rust",
        action="store_true",
        help="Also build from the extracted snapshot, using only the local Cargo dependency cache",
    )
    args = parser.parse_args()
    smoke(args.bundle, args.with_rust, args.sha256)
