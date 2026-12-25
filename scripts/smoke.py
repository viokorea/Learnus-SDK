"""Install a wheel in a temporary environment without build tools on PATH."""

import argparse
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import venv
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("wheel", type=Path)
    parser.add_argument(
        "--contracts",
        action="store_true",
        help="After the offline smoke test fetch pytest and exercise the built CLI and Rust example",
    )
    args = parser.parse_args()
    wheel = args.wheel.resolve(strict=True)
    root = Path(__file__).resolve().parents[1]
    example = root / "examples" / "explore.py"
    with tempfile.TemporaryDirectory() as tmp:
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

        run("-m", "pip", "install", "--no-index", "--no-deps", str(wheel))
        run(
            "-c",
            "import learnus,sys,importlib.metadata as meta\n"
            "dist = meta.distribution('learnus-sdk')\n"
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
