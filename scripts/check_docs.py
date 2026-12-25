"""Check Markdown links and execute the trusted SDK quickstarts against installed artifacts."""

from __future__ import annotations

import argparse
import os
import platform
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def read(name: str) -> str:
    return (ROOT / name).read_text(encoding="utf-8")


def links() -> None:
    total = 0
    for base in ("*.md", "docs/**/*.md", "crates/*/*.md"):
        for doc in ROOT.glob(base):
            text = doc.read_text(encoding="utf-8")
            for ref in re.findall(r"\]\(([^()\s]+)\)", text):
                if ref.startswith("https://"):
                    continue
                file, _, anchor = ref.partition("#")
                dest = (doc.parent / file).resolve() if file else doc
                if not dest.is_relative_to(ROOT) or not dest.exists():
                    raise ValueError(f"Broken link in {doc.name}: {ref}")
                if anchor:
                    headings = re.findall(
                        r"^#+ (.+)$", dest.read_text(encoding="utf-8"), re.MULTILINE
                    )
                    ids = {
                        re.sub(r"[^\w -]", "", h).lower().replace(" ", "-")
                        for h in headings
                    }
                    if anchor not in ids:
                        raise ValueError(f"Unknown heading in {doc.name}: {ref}")
                total += 1
    print(total, "local Markdown links checked")


def snippets(name: str, language: str) -> list[str]:
    fence = chr(96) * 3
    return re.findall(
        rf"^{fence}{language}\n(.*?)^{fence}$", read(name), re.MULTILINE | re.DOTALL
    )


def run(command: list[str], cwd: Path, data: bytes = b"") -> str:
    result = subprocess.run(
        command,
        input=data,
        cwd=cwd,
        stdout=subprocess.PIPE,
        check=True,
        timeout=600,
    )
    return result.stdout.decode("utf-8")


def examples() -> None:
    for lang in ("rust", "python", "toml", "sh"):
        original = snippets("README.md", lang)
        if not original or original != snippets("README.ko.md", lang):
            raise ValueError("The two quickstarts have drifted")
    for name in ("README.md", "crates/learnus-python/README.md", "docs/API.md"):
        (code,) = snippets(name, "python")
        output = run([sys.executable, "-I", "-X", "utf8", "-c", code], ROOT)
        if name != "docs/API.md" and "42:f:20" not in output:
            raise ValueError("Python example returned an unexpected key")
        if name == "README.md" and "2026-09-08 23:59" not in output:
            raise ValueError("Unexpected deadline")
    with tempfile.TemporaryDirectory() as tmp:
        external = Path(tmp)
        (external / "src").mkdir()
        (dep,) = snippets("README.md", "toml")
        dep = dep.replace("../Learnus-SDK/", ROOT.as_posix() + "/")
        (external / "Cargo.toml").write_text(
            '[workspace]\n[package]\nname="readme-consumer"\nversion="0.0.0"\nedition="2024"\n'
            "publish=false\n[profile.dev]\ndebug=0\n" + dep,
            encoding="utf-8",
        )
        (example,) = snippets("README.md", "rust")
        (function,) = snippets("docs/API.md", "rust")
        (external / "src/main.rs").write_text(
            example + "\n#[allow(dead_code)] mod host {\n" + function + "\n}\n",
            encoding="utf-8",
        )
        run(["cargo", "generate-lockfile", "--offline"], external)
        output = run(
            [
                "cargo",
                "run",
                "--locked",
                "--offline",
                "--target-dir",
                str(ROOT / "target"),
            ],
            external,
        )
        if "42:f:20" not in output:
            raise ValueError("Rust example returned an unexpected key")
        exe = ".exe" if os.name == "nt" else ""
        binary = (
            ROOT / "dist" / f"learnus-{sys.platform}-{platform.machine().lower()}{exe}"
        )
        cli = external / ("learnus" + exe)
        shutil.copyfile(binary, cli)
        cli.chmod(0o700)
        commands = set()
        for name in ("README.md", "crates/learnus-cli/README.md"):
            for block in snippets(name, "sh"):
                for line in block.splitlines():
                    if line.startswith("learnus "):
                        commands.add(line)
        if len(commands) < 8:
            raise ValueError("Missing CLI examples")
        for line in sorted(commands):
            args, _, source = line.partition(" < ")
            data = b""
            if source:
                if source != "crates/learnus-core/fixtures/synthetic/replay.json":
                    raise ValueError("Unexpected example input")
                data = (ROOT / source).read_bytes()
            result = run([str(cli), *shlex.split(args)[1:]], external, data)
            if not result.strip():
                raise ValueError("Empty CLI example output")
        print(
            "Bilingual quickstarts, native Python wheel, external Rust client and",
            len(commands),
            "CLI commands passed",
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--links-only", action="store_true")
    parser.add_argument("--examples-only", action="store_true")
    args = parser.parse_args()
    if not args.examples_only:
        links()
    if not args.links_only:
        examples()
