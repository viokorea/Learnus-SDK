"""Rust, installed CPython and CLI results must agree, including errors."""

import json
import os
from dataclasses import asdict
from pathlib import Path
from subprocess import run
from typing import Any

import learnus as sdk

ROOT = Path(__file__).resolve().parents[1]
EXT = ".exe" if os.name == "nt" else ""
CLI = Path(os.environ.get("LEARNUS_CLI", ROOT / "target" / "debug" / ("learnus" + EXT)))
RUST = Path(
    os.environ.get(
        "LEARNUS_CONTRACT", ROOT / "target" / "debug" / "examples" / ("contract" + EXT)
    )
)


def normalized(value: Any) -> Any:
    if value is None:
        return {"verified": True}
    obj = asdict(value)
    for row in obj.get("activities", []):
        for key in ("sequence", "lesson", "post_number"):
            if row[key] is None:
                del row[key]
    return json.loads(json.dumps(obj))


def test_contract() -> None:
    rust = json.loads(run([RUST], check=True, capture_output=True).stdout)
    with sdk.LearnUsClient.synthetic() as c:
        cases: dict[str, tuple[str, Any]] = {
            "check": ("check", c.check_session),
            "courses": ("courses", c.courses),
            "filtered": (
                "courses --semester 2026-2",
                lambda: c.courses(sdk.CourseFilter("2026-2")),
            ),
            "room": ("course 42", lambda: c.classroom("42")),
            "task": ("detail 42:a:21", lambda: c.detail("42:a:21")),
            "submissions": (
                "detail 42:a:21 --submissions",
                lambda: c.detail("42:a:21", submissions=True),
            ),
            "notice": ("detail 42:n:31", lambda: c.detail("42:n:31")),
            "metadata": ("metadata 42:f:20", lambda: c.metadata("42:f:20")),
            "attachment": (
                "metadata 42:a:21 --attachment 658a72bb35f620dd",
                lambda: c.metadata("42:a:21", "658a72bb35f620dd"),
            ),
            "verify": ("verify 42:f:20", lambda: c.stream("42:f:20", lambda _: None)),
            "restricted": (
                "verify 42:f:23",
                lambda: c.stream("42:f:23", lambda _: None),
            ),
            "video": ("verify 42:v:22", lambda: c.stream("42:v:22", lambda _: None)),
            "unsupported": ("detail 42:f:20", lambda: c.detail("42:f:20")),
            "missing": ("course 55", lambda: c.classroom("55")),
            "invalid": (
                "courses --semester bad",
                lambda: c.courses(sdk.CourseFilter("bad")),
            ),
            "empty": ("course 7", lambda: c.classroom("7")),
            "warning": ("course 99", lambda: c.classroom("99")),
            "expired": ("course 100", lambda: c.classroom("100")),
        }
        assert rust.keys() == cases.keys()
        for name, (args, fn) in cases.items():
            try:
                python = normalized(fn())
            except sdk.LearnUsError as exc:
                python = {"error": exc.code}
            cli = run(
                [CLI, "--synthetic", "--json", *args.split()],
                capture_output=True,
                check=False,
            )
            assert cli.returncode == (2 if "error" in rust[name] else 0), name
            assert rust[name] == python == json.loads(cli.stdout), name
            assert not cli.stderr and b"https:" not in cli.stdout


def test_cli_denies_and_redacts() -> None:
    for args, code in [
        (["courses"], "auth"),
        (["--opaque-sensitive-input"], "invalid"),
    ]:
        p = run([CLI, "--json", *args], capture_output=True, check=False)
        assert p.returncode == 2 and not p.stderr
        assert json.loads(p.stdout) == {"error": code}
    assert not json.loads(
        run([CLI, "doctor", "--json"], capture_output=True, check=True).stdout
    )["standalone_login"]
