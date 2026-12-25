"""Verify that the sdist independently builds the same working binding."""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from artifacts import OUT, ROOT, build_env, sanitize, scan


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--build-tools",
        type=Path,
        help="Isolate the build and resolve maturin only from this local wheel directory",
    )
    args = parser.parse_args()
    tools = ["--no-build-isolation"]
    if args.build_tools is not None:
        folder = args.build_tools.resolve(strict=True)
        if not folder.is_dir() or not list(folder.glob("maturin-*.whl")):
            parser.error("Expected a directory containing a maturin wheel")
        tools = ["--find-links", str(folder)]
    (sdist,) = OUT.glob("learnus_sdk-*.tar.gz")
    scan(sdist)
    # Cargo fingerprints can otherwise reuse old code across different source
    # archives with the same normalized mtimes, path package name and version.
    with tempfile.TemporaryDirectory() as tmp:
        scratch = Path(tmp)
        env = {
            k: v
            for k, v in build_env(scratch / "target").items()
            if not k.upper().startswith(("PIP_", "LEARNUS_"))
        }
        env.update(CARGO_NET_OFFLINE="true", PIP_CONFIG_FILE=os.devnull)
        subprocess.run(
            [
                sys.executable,
                "-m",
                "pip",
                "wheel",
                "--no-cache-dir",
                "--no-index",
                "--no-deps",
                *tools,
                "--wheel-dir",
                str(scratch),
                str(sdist),
            ],
            cwd=scratch,
            env=env,
            check=True,
        )
        (wheel,) = scratch.glob("*.whl")
        sanitize(wheel)
        scan(wheel)
        subprocess.run(
            [sys.executable, str(ROOT / "scripts/smoke.py"), str(wheel)],
            cwd=scratch,
            check=True,
        )


if __name__ == "__main__":
    main()
