"""Measure registry-free fixture traversal. Install the wheel first."""

from __future__ import annotations

import argparse
import hashlib
import importlib.metadata
import json
import math
import os
import platform
import statistics
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import Any

import legacy
import psutil

ROOT = legacy.ROOT


def worker(cmd: list[str]) -> dict[str, Any]:
    # Keep child alive until its peak working set has been read.
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        assert p.stdout is not None
        line = p.stdout.readline()
        if not line:
            raise RuntimeError(f"worker failed: {cmd[0]}")
        row: dict[str, Any] = json.loads(line)
        # A Windows virtualenv may start a separate interpreter via a launcher.
        pid = row.pop("pid", p.pid)
        peak: int
        if sys.platform == "win32":
            peak = psutil.Process(pid).memory_info().peak_wset
        elif sys.platform == "darwin":
            # Darwin reports ru_maxrss in bytes for this child, including native workers.
            assert p.stdin is not None
            p.stdin.close()
            _, status_code, usage = os.wait4(p.pid, 0)
            p.returncode = os.waitstatus_to_exitcode(status_code)
            if p.returncode != 0:
                raise RuntimeError("benchmark worker failed")
            return {**row, "peak_rss": usage.ru_maxrss}
        else:
            status = Path(f"/proc/{pid}/status").read_text()
            peak = int(status.split("VmHWM:", 1)[1].split()[0]) * 1024
        p.communicate(b"\n", timeout=10)
        assert p.returncode == 0
        return {**row, "peak_rss": peak}


def stats(data: list[int]) -> dict[str, float]:
    return {
        "p50_us": statistics.median(data) / 1000,
        "p95_us": sorted(data)[math.ceil(len(data) * 0.95) - 1] / 1000,
        "operations_per_second": 1e9 / statistics.mean(data),
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--archive",
        type=Path,
        help="Optional authorized checkout of the pinned private baseline",
    )
    ap.add_argument(
        "--archive-revision", default="HEAD", help="Full commit ID for --archive"
    )
    ap.add_argument("--out", type=Path, default=ROOT / "benchmarks" / "windows.json")
    ap.add_argument("--count", type=int, default=1000)
    ap.add_argument("--warmup", type=int, default=100)
    ns = ap.parse_args()
    if ns.count <= 0 or ns.warmup < 0:
        ap.error("Use a positive count and a nonnegative warmup")
    exe = ".exe" if os.name == "nt" else ""
    runners: dict[str, list[str]] = {}
    args = [str(ns.count), str(ns.warmup)]
    if ns.archive:
        runners["legacy"] = [
            str(legacy.build(ns.archive, ns.archive_revision)) + exe,
            *args,
        ]
    subprocess.run(
        ["cargo", "build", "--release", "--locked", "--example", "measure"],
        cwd=ROOT,
        check=True,
    )
    runners["rust"] = [
        str(ROOT / "target" / "release" / "examples" / "measure") + exe,
        *args,
    ]
    for name in ("native", "typed"):
        runners[name] = [
            sys.executable,
            "-I",
            str(ROOT / "scripts" / "py_measure.py"),
            *args,
            name,
        ]
    results = {}
    for name, cmd in runners.items():
        row = worker(cmd)
        row.update(stats(row["ns"]))
        print(name, {k: v for k, v in row.items() if k != "ns"})
        results[name] = row
    times = [
        int(
            subprocess.check_output(
                [
                    sys.executable,
                    "-I",
                    "-c",
                    "import time;s=time.perf_counter_ns();import learnus;print(time.perf_counter_ns()-s)",
                ]
            )
        )
        for _ in range(20)
    ]
    import learnus

    def session(_: int) -> None:
        with learnus.LearnUsClient.synthetic() as c:
            c.courses()
            c.classroom("42")
            c.cancel()

    lifecycle = []
    teardown = []
    with ThreadPoolExecutor(max_workers=8) as pool:
        for _ in range(30):
            start = time.perf_counter_ns()
            list(pool.map(session, range(8)))
            lifecycle.append(time.perf_counter_ns() - start)
        for _ in range(30):
            clients = [learnus.LearnUsClient.synthetic() for _ in range(8)]
            for client in clients:
                client.courses()
                client.classroom("42")
            start = time.perf_counter_ns()
            list(pool.map(learnus.LearnUsClient.close, clients))
            teardown.append(time.perf_counter_ns() - start)
            for client in clients:
                try:
                    client.check_session()
                except learnus.ClosedError:
                    continue
                raise RuntimeError("client remained open")
    fixtures = ROOT / "crates" / "learnus-core" / "fixtures" / "synthetic"
    data = {
        "archive_source_sha256": legacy.SOURCE_DIGEST if ns.archive else None,
        "sdk_core_tree": subprocess.check_output(
            ["git", "rev-parse", "HEAD:crates/learnus-core"], cwd=ROOT, text=True
        ).strip()
        if (ROOT / ".git").exists()
        else None,
        "python_distribution": importlib.metadata.version("learnus-sdk"),
        "profile": "release",
        "count": ns.count,
        "warmup": ns.warmup,
        "os": platform.platform(),
        "python": platform.python_version(),
        "machine": platform.machine(),
        "cores": os.cpu_count(),
        "processor": platform.processor(),
        "rustc": subprocess.check_output(["rustc", "-V"], text=True).strip(),
        "fixtures": {
            x.name: hashlib.sha256(x.read_bytes()).hexdigest()
            for x in sorted(fixtures.iterdir())
        },
        "results": results,
        "cold_import": {"ns": times, **stats(times)},
        "eight_clients": {"ns": lifecycle, **stats(lifecycle)},
        "close_eight": {"ns": teardown, **stats(teardown)},
    }
    ns.out.parent.mkdir(exist_ok=True, parents=True)
    ns.out.write_text(
        json.dumps(data, ensure_ascii=False, indent=1) + "\n", encoding="utf8"
    )


if __name__ == "__main__":
    main()
