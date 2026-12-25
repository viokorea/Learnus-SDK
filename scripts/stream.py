"""Measure a separate, bounded-memory client using a local synthetic server."""

import hashlib
import json
import os
import subprocess
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread
from typing import Any

from bench import ROOT, worker

BLOCK = b"x" * 65536
FIXTURES = ROOT / "crates" / "learnus-core" / "fixtures" / "synthetic"
PAGES = {
    "/": (FIXTURES / "home.html").read_bytes(),
    "/local/ubion/user/index.php?year=all&semester=all": (
        FIXTURES / "history.html"
    ).read_bytes(),
    "/course/view.php?id=42": (FIXTURES / "room.html").read_bytes(),
    "/mod/ubboard/view.php?id=10": (FIXTURES / "board.html").read_bytes(),
    "/mod/ubboard/view.php?id=10&page=2": (FIXTURES / "board2.html").read_bytes(),
    "/mod/ubboard/view.php?id=11": b"<ul class='article-list'>No posts</ul>",
    "/mod/ubboard/view.php?id=12": b"<ul class='article-list'>No posts</ul>",
}


class Handler(BaseHTTPRequestHandler):
    blocks = 0

    def log_message(self, format: str, *args: Any) -> None:
        pass

    def do_GET(self) -> None:
        if self.path in PAGES:
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write(PAGES[self.path])
        elif self.path == "/mod/resource/view.php?id=20":
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", "attachment")
            self.send_header("Content-Length", str(len(BLOCK) * self.blocks))
            self.end_headers()
            try:
                for _ in range(self.blocks):
                    self.wfile.write(BLOCK)
            except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
                pass
        else:
            self.send_error(404)


def main() -> None:
    subprocess.run(
        [
            "cargo",
            "build",
            "--release",
            "--locked",
            "-p",
            "learnus-core",
            "--example",
            "stream_probe",
            "--features",
            "loopback-tests",
        ],
        cwd=ROOT,
        check=True,
    )
    exe = (
        ROOT
        / "target"
        / "release"
        / "examples"
        / ("stream_probe.exe" if os.name == "nt" else "stream_probe")
    )
    rows = []
    with HTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            for size in (1, 64, 256):
                Handler.blocks = size * 16
                expected = hashlib.sha256()
                for _ in range(Handler.blocks):
                    expected.update(BLOCK)
                for mode in ("complete", "complete", "complete", "cancel"):
                    row = worker([str(exe), str(server.server_port), mode])
                    row.update({"mode": mode, "mib": size})
                    if mode == "complete":
                        assert row["receipt"] == {
                            "bytes": size * 1024**2,
                            "sha256": expected.hexdigest(),
                        }
                        row["mib_per_s"] = size * 1e9 / row["ns"]
                    else:
                        assert row["receipt"] is None and row["cancel_ns"] is not None
                    rows.append(row)
                    print(size, mode, row["peak_rss"], row["max_chunk"])
        finally:
            server.shutdown()
            thread.join()
    dest = ROOT / "benchmarks" / "stream.json"
    dest.parent.mkdir(exist_ok=True)
    dest.write_text(json.dumps(rows, indent=1) + "\n", encoding="utf8")


if __name__ == "__main__":
    main()
