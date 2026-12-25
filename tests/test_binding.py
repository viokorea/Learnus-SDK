"""Run against the installed package. Only synthetic data."""

from concurrent.futures import ThreadPoolExecutor
from dataclasses import FrozenInstanceError
from hashlib import sha256
from threading import Event
from typing import Literal, NoReturn, get_args, get_origin, get_type_hints

import learnus as sdk
import pytest


def ready() -> sdk.LearnUsClient:
    c = sdk.LearnUsClient.synthetic()
    c.courses()
    c.classroom("42")
    return c


def test_no_implicit_network() -> None:
    with pytest.raises(sdk.AuthenticationError, match="^auth$"):
        sdk.LearnUsClient()
    with pytest.raises(sdk.InvalidError):
        sdk.LearnUsClient.synthetic(max_pages=0)
    with pytest.raises(sdk.InvalidError):
        sdk.LearnUsClient.synthetic(max_file_bytes=2**64)
    with pytest.raises(sdk.InvalidError):
        sdk.LearnUsClient.synthetic(max_file_bytes=-1)


def test_types_text_and_context() -> None:
    annotation = get_type_hints(sdk.Activity)["type"]
    assert annotation == sdk.Kind
    assert get_origin(annotation) is Literal
    assert set(get_args(annotation)) == {
        "assignment",
        "notice",
        "post",
        "video",
        "file",
    }
    with sdk.LearnUsClient(session=sdk.Session.SYNTHETIC) as c:
        result = c.courses(sdk.CourseFilter(semester="2026-2"))
        assert len(result) == 1
        course = next(iter(result))
        assert course.name == "자료구조" and course.id == "42"
        with pytest.raises(FrozenInstanceError):
            course.name = "changed"  # type: ignore[misc]  # verify runtime immutability
        room = c.classroom(course.id)
        first = room.activities[0]
        assert first.sequence == (0, 0) and first.kind == "file"
        assert first.lesson and first.lesson.topics
        assert first.lesson.period == "2026-09-01"
        detail = c.detail("42:a:21")
        assert detail.deadline == "2026-09-08 23:59"
        assert "🧪" in detail.body and detail.submission_status is None
        assert "mine" not in repr(detail)
        assert c.metadata(first.key).content_length is None
        assert c.metadata("42:a:21", detail.attachments[0].id).content_length == 24
        assert c.classroom("99").warning == "forbidden"
    c.close()
    with pytest.raises(sdk.ClosedError, match="closed"):
        c.courses()


def test_errors_are_fixed_and_no_cross_client_links() -> None:
    with ready() as a, ready() as b:
        private = a.detail("42:a:21", submissions=True, attachments=False)
        assert private.submission_status == "제출 완료"
        file = private.attachments[0]
        assert file.kind == "submission" and file.name not in repr(file)
        assert a.metadata("42:a:21", file.id).content_length == 24
        with pytest.raises(sdk.MissingError):
            b.metadata("42:a:21", file.id)
        with pytest.raises(sdk.MissingError) as e:
            a.classroom("opaque-sensitive-input")
        assert str(e.value) == e.value.code == "missing"
        with pytest.raises(sdk.RestrictedError):
            b.stream("42:v:22", lambda _: pytest.fail())
        with pytest.raises(sdk.SessionExpiredError):
            b.classroom("100")
        a.cancel()
        with pytest.raises(sdk.CancelledError):
            a.courses()
        assert len(b.courses()) == 4


def test_callback_error_and_cancellation() -> None:
    class Stop(Exception):
        pass

    def fail(_: bytes) -> NoReturn:
        raise Stop("callback")

    with ready() as c:
        with pytest.raises(Stop, match="callback"):
            c.stream("42:f:20", fail)
        parts: list[bytes] = []
        receipt = c.stream("42:f:20", parts.append)
        assert (
            receipt.bytes == 24
            and receipt.sha256 == sha256(b"".join(parts)).hexdigest()
        )
        assert max(map(len, parts)) <= sdk.BUFFER_BYTES
        with pytest.raises(sdk.CancelledError):
            c.stream("42:f:20", lambda _: c.cancel())


def test_concurrent_close_inside_stream() -> None:
    entered = Event()
    release = Event()

    def callback(_: bytes) -> None:
        entered.set()
        assert release.wait(5)

    with ready() as c, ThreadPoolExecutor(max_workers=4) as pool:
        futures = [pool.submit(c.detail, "42:n:31") for _ in range(20)]
        assert all(f.result(timeout=5).body.endswith("Welcome!") for f in futures)
        worker = pool.submit(c.stream, "42:f:20", callback)
        assert entered.wait(5)
        c.close()
        release.set()
        with pytest.raises(sdk.CancelledError):
            worker.result(timeout=5)


def test_limits_and_incomplete_results() -> None:
    with sdk.LearnUsClient.synthetic(max_pages=1, max_file_bytes=8) as c:
        c.courses()
        assert c.classroom("42").warning == "limit"
        with pytest.raises(sdk.LimitError):
            c.stream("42:f:20", lambda _: pytest.fail())
