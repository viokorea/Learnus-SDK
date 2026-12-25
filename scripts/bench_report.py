"""Recompute candidate metrics and verify raw sample and fixture integrity."""

import hashlib
import json
import math
import statistics
import subprocess
from pathlib import Path
from typing import Any

from legacy import SOURCE_DIGEST

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "benchmarks"


def load(name: str) -> dict[str, Any]:
    raw: dict[str, Any] = json.loads((DATA / name).read_text(encoding="utf8"))
    return raw


def main() -> None:
    files = sorted(DATA.glob("windows-final-*.json"))
    if len(files) != 5:
        raise ValueError("Expected five final runs")
    rows = [load(path.name) for path in files]
    if rows[0]["archive_source_sha256"] != SOURCE_DIGEST:
        raise ValueError("Unexpected original parser inputs")
    if (ROOT / ".git").exists():
        tree = subprocess.check_output(
            ["git", "rev-parse", "HEAD:crates/learnus-core"], cwd=ROOT, text=True
        ).strip()
        if tree != rows[0]["sdk_core_tree"]:
            raise ValueError("Core has changed since the final measurements")
    fixtures = ROOT / "crates/learnus-core/fixtures/synthetic"
    checksums = {
        p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in fixtures.iterdir()
    }
    for row in rows:
        if row["fixtures"] != checksums:
            raise ValueError("Run refers to different fixture inputs")
        for key in (
            "sdk_core_tree",
            "archive_source_sha256",
            "profile",
            "os",
            "machine",
            "processor",
            "cores",
            "python_distribution",
            "python",
            "rustc",
            "count",
            "warmup",
        ):
            if row[key] != rows[0][key]:
                raise ValueError(f"Incompatible metadata for {key}")
        for r in row["results"].values():
            if len(r["ns"]) != row["count"]:
                raise ValueError("Incomplete benchmark sample")
            if any(v <= 0 for v in r["ns"]) or r["peak_rss"] <= 0:
                raise ValueError("Invalid benchmark sample")
        for field, samples in (
            ("cold_import", 20),
            ("eight_clients", 30),
            ("close_eight", 30),
        ):
            if len(row[field]["ns"]) != samples:
                raise ValueError(f"Incomplete {field} sample")
    print(
        len(rows),
        "runs,",
        rows[0]["count"],
        "samples each,",
        rows[0]["warmup"],
        "warmups",
    )
    print("Core tree", rows[0]["sdk_core_tree"])
    for name in (
        "legacy",
        "rust",
        "native",
        "typed",
        "cold_import",
        "eight_clients",
        "close_eight",
    ):
        group = [row["results"].get(name) or row[name] for row in rows]
        values: dict[str, list[float]] = {"p50_us": [], "p95_us": [], "throughput": []}
        for entry in group:
            samples = entry["ns"]
            values["p50_us"].append(statistics.median(samples) / 1000)
            values["p95_us"].append(
                sorted(samples)[math.ceil(0.95 * len(samples)) - 1] / 1000
            )
            values["throughput"].append(1e9 / statistics.mean(samples))
            for label, raw in [
                ("p50_us", "p50_us"),
                ("p95_us", "p95_us"),
                ("throughput", "operations_per_second"),
            ]:
                if not math.isclose(values[label][-1], entry[raw], rel_tol=1e-12):
                    raise ValueError(f"Inconsistent {raw} in {name}")
            if "peak_rss" in entry:
                values.setdefault("peak_mib", []).append(entry["peak_rss"] / 2**20)
                values.setdefault("cancel_ns", []).append(entry["cancel_ns"])
        print(name, {k: round(statistics.median(v), 3) for k, v in values.items()})
    for field in ("p95_us", "peak_rss", "operations_per_second"):
        base = [r["results"]["legacy"][field] for r in rows]
        sdk = [r["results"]["rust"][field] for r in rows]
        print(
            field,
            "median change %",
            round(100 * (statistics.median(sdk) / statistics.median(base) - 1), 2),
        )
    stream = json.loads((DATA / "stream.json").read_text(encoding="utf8"))
    for size in (1, 64, 256):
        complete = [r for r in stream if r["mib"] == size and r["mode"] == "complete"]
        (cancel,) = [r for r in stream if r["mib"] == size and r["mode"] == "cancel"]
        digest = hashlib.sha256()
        for _ in range(size * 16):
            digest.update(b"x" * 65536)
        expected = {"bytes": size * 2**20, "sha256": digest.hexdigest()}
        if len(complete) != 3 or any(r["receipt"] != expected for r in complete):
            raise ValueError("Incomplete stream verification")
        if (
            cancel["receipt"] is not None
            or not 2**20 <= cancel["received"] < 2**20 + 65536
        ):
            raise ValueError("Cancellation delivered excess data")
        if not all(0 < r["max_chunk"] <= 65536 for r in [*complete, cancel]):
            raise ValueError("Chunk bound violated")
        print(
            size,
            "MiB",
            round(statistics.median(size * 1e9 / r["ns"] for r in complete), 2),
            "MiB/s, peak",
            round(statistics.median(r["peak_rss"] / 2**20 for r in complete), 3),
            "MiB, cancel",
            cancel["cancel_ns"] / 1000,
            "us",
        )


if __name__ == "__main__":
    main()
