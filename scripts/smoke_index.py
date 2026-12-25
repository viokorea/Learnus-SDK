"""Resolve a candidate by package name and version on an isolated loopback index."""

from __future__ import annotations

import os
import subprocess
import tempfile
import venv
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from typing import Any

from artifacts import OUT, ROOT, scan
from finalize import PY_VERSION, WHEEL, sha

SIMPLE = "/simple/learnus-sdk/"


def smoke(folder: Path) -> None:
    pages = {}
    links = []
    requests: list[str] = []
    for wheel in sorted(folder.glob(WHEEL + "*.whl")):
        scan(wheel)
        route = "/packages/" + wheel.name
        pages[route] = wheel
        links.append(
            f'<a href="{route}#sha256={sha(wheel)}" data-requires-python="&gt;=3.10">{wheel.name}</a>'
        )
    if not links:
        raise ValueError("No wheels to test")
    index = (
        "<!doctype html><html><body>" + "\n".join(links) + "</body></html>"
    ).encode()

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, format: str, *args: Any) -> None:
            pass

        def do_GET(self) -> None:
            if self.path == SIMPLE:
                content, kind = index, "text/html; charset=UTF-8"
            elif self.path in pages:
                content, kind = (
                    pages[self.path].read_bytes(),
                    "application/octet-stream",
                )
            else:
                self.send_error(404)
                return
            requests.append(self.path)
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(content)))
            self.end_headers()
            self.wfile.write(content)

    with (
        tempfile.TemporaryDirectory() as tmp,
        ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server,
    ):
        venv.EnvBuilder(with_pip=True).create(tmp)
        folder_bin = Path(tmp) / ("Scripts" if os.name == "nt" else "bin")
        python = str(folder_bin / ("python.exe" if os.name == "nt" else "python"))
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.upper().startswith(("LEARNUS_", "PIP_", "PYTHON", "RUST", "CARGO"))
            and not k.upper().endswith("_PROXY")
        }
        env.update(
            PATH=str(folder_bin), PIP_CONFIG_FILE=os.devnull, NO_PROXY="127.0.0.1"
        )

        def run(*args: str) -> None:
            subprocess.run(
                [python, "-I", "-X", "utf8", *args],
                cwd=tmp,
                check=True,
                env=env,
                timeout=90,
            )

        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            run(
                "-m",
                "pip",
                "--isolated",
                "install",
                "--disable-pip-version-check",
                "--only-binary=:all:",
                "--no-deps",
                "--no-cache-dir",
                "--no-input",
                "--index-url",
                f"http://127.0.0.1:{server.server_port}/simple",
                f"learnus-sdk=={PY_VERSION}",
            )
        finally:
            server.shutdown()
            thread.join()
        downloaded = [pages[path] for path in requests if path in pages]
        if SIMPLE not in requests or len(downloaded) != 1:
            raise ValueError("Expected one wheel resolved from this index")
        run(str(ROOT / "examples/explore.py"))
        print("Installed via isolated index", downloaded[0].name)


if __name__ == "__main__":
    smoke(OUT)
