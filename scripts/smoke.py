"""Install a local wheel or explicitly check the reviewed PyPI release."""

import argparse
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import venv
from pathlib import Path

from finalize import PY_VERSION, SDIST, WHEEL


def published_requirement(checksums: Path) -> str:
    """Allow pip to select only a wheel recorded in the reviewed release."""
    allowed = {
        WHEEL + "win_amd64.whl",
        WHEEL + "manylinux_2_28_x86_64.whl",
        WHEEL + "macosx_11_0_arm64.whl",
        SDIST,
    }
    hashes = []
    for line in checksums.read_text(encoding="ascii").splitlines():
        digest, _, name = line.partition("  ")
        if name not in allowed or not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError("Unexpected release checksum")
        allowed.remove(name)
        if name.endswith(".whl"):
            hashes.append("--hash=sha256:" + digest)
    if allowed:
        raise ValueError("Missing release checksums")
    return " ".join([f"learnus-sdk=={PY_VERSION}", *hashes]) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("wheel", type=Path, nargs="?")
    source.add_argument(
        "--pypi",
        action="store_true",
        help="Install from PyPI using the wheel hashes recorded in docs/evidence",
    )
    parser.add_argument(
        "--contracts",
        action="store_true",
        help="After installation fetch pytest and exercise the built CLI and Rust example",
    )
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    example = root / "examples" / "explore.py"
    with tempfile.TemporaryDirectory() as tmp:
        if args.pypi:
            sums = root / "docs" / "evidence" / PY_VERSION / "SHA256SUMS"
            requirements = Path(tmp) / "approved.txt"
            requirements.write_text(published_requirement(sums), encoding="ascii")
            install = [
                "--index-url",
                "https://pypi.org/simple",
                "--no-cache-dir",
                "--require-hashes",
                "--only-binary=:all:",
                "-r",
                str(requirements),
            ]
        else:
            install = ["--no-index", str(args.wheel.resolve(strict=True))]
        venv.EnvBuilder(with_pip=True).create(tmp)
        folder = Path(tmp) / ("Scripts" if os.name == "nt" else "bin")
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.upper().startswith(("CARGO", "RUST", "PYTHON", "PIP_", "LEARNUS_"))
        }
        env.update(
            PATH=str(folder),
            PIP_CONFIG_FILE=os.devnull,
            PIP_DISABLE_PIP_VERSION_CHECK="1",
        )
        if shutil.which("cargo", path=env["PATH"]) or shutil.which(
            "rustc", path=env["PATH"]
        ):
            raise RuntimeError("unexpected Rust toolchain")

        def run(*args: str, cwd: Path | str = tmp) -> None:
            subprocess.run(
                [
                    str(folder / ("python.exe" if os.name == "nt" else "python")),
                    "-I",
                    "-X",
                    "utf8",
                    *args,
                ],
                env=env,
                cwd=cwd,
                check=True,
                timeout=180,
            )

        run(
            "-m",
            "pip",
            "--isolated",
            "install",
            "--disable-pip-version-check",
            "--no-input",
            "--no-deps",
            *install,
        )
        run(
            "-c",
            "import learnus,sys,importlib.metadata as meta\n"
            "dist = meta.distribution('learnus-sdk')\n"
            f"if dist.version != '{PY_VERSION}': raise RuntimeError('Wrong version')\n"
            "notices = dist.read_text('licenses/THIRD_PARTY_NOTICES.txt') or ''\n"
            "if 'Source for unchanged MPL components' not in notices:\n"
            "    raise RuntimeError('Third-party notices missing after installation')\n"
            "print(sys.version.split()[0], learnus.BUFFER_BYTES)",
        )
        run(str(example))
        run("-m", "pip", "check")
        if args.contracts:
            suffix = ".exe" if os.name == "nt" else ""
            cli = f"learnus-{sys.platform}-{platform.machine().lower()}{suffix}"
            env["LEARNUS_CLI"] = str((root / "dist" / cli).resolve(strict=True))
            (requirement,) = (
                line
                for line in (root / "requirements-dev.txt")
                .read_text(encoding="utf-8")
                .splitlines()
                if line.startswith("pytest==")
            )
            run("-m", "pip", "install", "--only-binary=:all:", requirement)
            print("Checking contracts on", platform.python_version(), flush=True)
            run("-m", "pytest", "-q", "tests", cwd=root)
            run("-m", "pip", "check")


if __name__ == "__main__":
    main()
