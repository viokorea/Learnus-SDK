import json
from subprocess import run

import learnus as sdk
import pytest
from test_contract import CLI, ROOT, normalized


def test_custom_offline_contract() -> None:
    raw = (ROOT / "crates/learnus-core/fixtures/synthetic/replay.json").read_bytes()
    with sdk.LearnUsClient.replay(raw) as client:
        assert next(iter(client.courses())).name == "2026_11_여름"
        client.classroom("8")
        task = client.detail("8:a:80")
        assert task.body == "점검"
        cli = run(
            [CLI, "--replay", "--json", "detail", "8:a:80"],
            input=raw,
            capture_output=True,
            check=True,
        )
        assert normalized(task) == json.loads(cli.stdout)
    with pytest.raises(sdk.InvalidError):
        sdk.LearnUsClient.replay(b"not json")
    with pytest.raises(sdk.RestrictedError):
        sdk.LearnUsClient.replay(
            b'{"version":1,"pages":{"/":"","//other.invalid/":""}}'
        )


def test_page_restrictions_precede_any_file_request() -> None:
    raw = (ROOT / "crates/learnus-core/fixtures/synthetic/replay.json").read_bytes()
    raw = raw.replace(
        b"class='activityinstance'", b"class='activityinstance' data-download='false'"
    )
    with sdk.LearnUsClient.replay(raw) as client:
        client.courses()
        assert client.classroom("8").activities[0].restricted is True
        with pytest.raises(sdk.RestrictedError):
            client.detail("8:a:80")
    p = run(
        [CLI, "--replay", "--json", "detail", "8:a:80"],
        input=raw,
        capture_output=True,
        check=False,
    )
    assert p.returncode == 2
    assert json.loads(p.stdout) == {"error": "restricted"}
