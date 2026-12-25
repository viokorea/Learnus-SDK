"""Package and consume the release candidates without registry publication."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from artifacts import OUT, ROOT, scan


def main() -> None:
    target = ROOT / "target"
    packages = target / "package"
    lock = (ROOT / "Cargo.lock").read_bytes()
    env = {**os.environ, "CARGO_TARGET_DIR": str(target)}
    meta = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
            env=env,
        )
    )
    versions = {p["name"]: p["version"] for p in meta["packages"]}
    if len(set(versions.values())) != 1:
        raise RuntimeError("SDK crate versions differ")
    version = versions["learnus-core"]

    def run(*args: str, cwd: Path = ROOT) -> None:
        print("+", *args, flush=True)
        subprocess.run(args, cwd=cwd, check=True, env=env)

    for name in ("learnus-core", "learnus-cli"):
        # The CLI's published manifest must declare the exact Core version.
        # Until publication, use a local patch solely during Cargo verification.
        patch = (
            ["--config", "patch.crates-io.learnus-core.path='crates/learnus-core'"]
            if name == "learnus-cli"
            else []
        )
        run("cargo", "package", "--locked", "-p", name, *patch)
        scan(packages / f"{name}-{version}.crate")
        if (ROOT / "Cargo.lock").read_bytes() != lock:
            raise RuntimeError("Packaging changed Cargo.lock")

    # Exercise the extracted Core from a separate workspace and the actual
    # installed CLI. Only the source checkout and Cargo cache are required.
    with tempfile.TemporaryDirectory() as tmp:
        external = Path(tmp)
        (external / "src").mkdir()
        package = packages / f"learnus-core-{version}"
        shutil.copy2(package / "examples" / "explore.rs", external / "src" / "main.rs")
        (external / "Cargo.toml").write_text(
            '[workspace]\n[package]\nname = "sdk-consumer"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n'
            "[profile.dev]\ndebug = 0\n[dependencies]\n"
            f'learnus-core = {{ path = {json.dumps(package.as_posix())}, version = "={version}" }}\n',
            encoding="utf8",
        )
        run("cargo", "run", "--offline", cwd=external)
        run(
            "cargo",
            "install",
            "--offline",
            "--locked",
            "--path",
            "crates/learnus-cli",
            "--root",
            tmp,
        )
        command = external / "bin" / ("learnus.exe" if os.name == "nt" else "learnus")
        result = json.loads(
            subprocess.check_output(
                [str(command), "--synthetic", "--json", "verify", "42:f:20"],
                cwd=external,
            )
        )
        if result != {
            "bytes": 24,
            "sha256": "88f668fbb8bd18232178a725c57c8368e1988f40b82e5f1ec5d3269598d3d109",
        }:
            raise RuntimeError("Unexpected CLI fixture receipt")
        print("Installed CLI verified", flush=True)
    OUT.mkdir(exist_ok=True)
    for name in ("learnus-core", "learnus-cli"):
        shutil.copy2(packages / f"{name}-{version}.crate", OUT)
    shutil.copy2(ROOT / "LICENSE", OUT)


if __name__ == "__main__":
    main()
