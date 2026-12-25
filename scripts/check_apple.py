"""Check Apple targets from Windows. Does not link, run or claim Mac support."""

from __future__ import annotations

import argparse
import importlib.metadata
import os
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def check(arch: str, port: Path | None) -> None:
    if os.name != "nt":
        raise RuntimeError(
            "Use native builds on a Mac. These Zig wrappers are for Windows."
        )
    target = f"{arch}-apple-darwin"
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.upper().startswith(
            ("LEARNUS_", "WEBVIEW2_", "TAURI_", "PYO3_", "CARGO_PROFILE_")
        )
    }
    sdk = {**env, "PYO3_CROSS": "1", "PYO3_CROSS_PYTHON_VERSION": "3.10"}
    flags = ["--locked", "--target", target]
    subprocess.run(
        ["cargo", "check", *flags, "--workspace", "--all-targets", "--all-features"],
        env=sdk,
        cwd=ROOT,
        check=True,
    )
    subprocess.run(
        ["cargo", "build", *flags, "-p", "learnus-core"],
        cwd=ROOT,
        env=env,
        check=True,
    )
    if port:
        folder = port.resolve() / "desktop"
        subprocess.run(
            ["node", "scripts/verify-sdk.mjs"], cwd=folder, env=env, check=True
        )
        zig = Path(
            str(
                importlib.metadata.distribution("ziglang").locate_file(
                    "ziglang/zig.exe"
                )
            )
        )
        if not zig.is_file():
            raise RuntimeError("Install the Windows ziglang wheel for the C compiler")
        tools = ROOT / ".work/apple-check" / arch
        tools.mkdir(parents=True, exist_ok=True)
        cc = tools / "mac-cc.cmd"
        ar = tools / "mac-ar.cmd"
        # cc-rs emits a Clang target spelling. Zig spells the same triple differently.
        spelling = "arm64" if arch == "aarch64" else arch
        cc.write_text(
            '@echo off\nset "args=%*"\n'
            f'"%SDK_ZIG%" cc -target {arch}-macos %args:{spelling}-apple-macosx={arch}-macos%\n',
            encoding="ascii",
            newline="\r\n",
        )
        ar.write_text(
            '@echo off\n"%SDK_ZIG%" ar %*\n', encoding="ascii", newline="\r\n"
        )
        env.update(
            SDK_ZIG=str(zig),
            MACOSX_DEPLOYMENT_TARGET="11.0",
        )
        key = target.replace("-", "_")
        env["CC_" + key] = str(cc)
        env["AR_" + key] = str(ar)
        subprocess.run(
            ["cargo", "rustc", *flags, "--lib", "--crate-type", "rlib"],
            cwd=folder / "src-tauri",
            env=env,
            check=True,
        )
        subprocess.run(
            [
                "cargo",
                "check",
                *flags,
                "--release",
                "--features",
                "tauri/custom-protocol",
                "--lib",
                "--bin",
                "desktop",
            ],
            cwd=folder / "src-tauri",
            env=env,
            check=True,
        )
        subprocess.run(
            [
                "cargo",
                "check",
                *flags,
                "--tests",
                "--example",
                "sdk_auth_check",
                "--features",
                "sdk-auth-check",
            ],
            cwd=folder / "src-tauri",
            env=env,
            check=True,
        )
    print("Cross-compiled", target, "without native link or execution.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", choices=["aarch64", "x86_64"], default="aarch64")
    parser.add_argument("--archive-port", type=Path)
    args = parser.parse_args()
    check(args.arch, args.archive_port)
