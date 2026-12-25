"""Typed, blocking LearnUs client. No credentials or live login in this build."""

from __future__ import annotations

import json
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from enum import Enum
from types import TracebackType
from typing import Literal, ParamSpec, TypeVar, final

from ._native import BUFFER_BYTES as BUFFER_BYTES
from ._native import CoreError, NativeClient


class LearnUsError(Exception):
    """A fixed Core code, with no underlying URL or response body."""

    def __init__(self, code: str):
        super().__init__(code)
        self.code = code


class AuthenticationError(LearnUsError): ...


class SessionExpiredError(AuthenticationError): ...


class ForbiddenError(LearnUsError): ...


class RestrictedError(LearnUsError): ...


class MissingError(LearnUsError): ...


class ParseError(LearnUsError): ...


class NetworkError(LearnUsError): ...


class RequestTimeoutError(NetworkError): ...


class RateLimitError(NetworkError): ...


class CancelledError(LearnUsError): ...


class ClosedError(LearnUsError): ...


class LimitError(LearnUsError): ...


class InvalidError(LearnUsError): ...


class UnsupportedError(LearnUsError): ...


class PartialError(NetworkError): ...


class EmptyError(ParseError): ...


class SinkError(LearnUsError): ...


_ERRORS: dict[str, type[LearnUsError]] = {
    "auth": AuthenticationError,
    "expired": SessionExpiredError,
    "forbidden": ForbiddenError,
    "restricted": RestrictedError,
    "missing": MissingError,
    "parse": ParseError,
    "network": NetworkError,
    "timeout": RequestTimeoutError,
    "busy": RateLimitError,
    "cancelled": CancelledError,
    "paused": CancelledError,
    "closed": ClosedError,
    "limit": LimitError,
    "invalid": InvalidError,
    "unsupported": UnsupportedError,
    "partial": PartialError,
    "empty": EmptyError,
    "sink": SinkError,
}

_P = ParamSpec("_P")
_T = TypeVar("_T")


def _call(fn: Callable[_P, _T], *args: _P.args, **kwargs: _P.kwargs) -> _T:
    try:
        return fn(*args, **kwargs)
    except CoreError as exc:
        code = str(exc)
        raise _ERRORS.get(code, LearnUsError)(code) from None


class Session(Enum):
    """Only the built-in synthetic adapter is enabled for standalone use."""

    SYNTHETIC = "synthetic"


@dataclass(frozen=True, slots=True)
class CourseFilter:
    semester: str | None = None


@dataclass(frozen=True, slots=True)
class Course:
    id: str
    name: str = field(repr=False)
    semester: str


@dataclass(frozen=True, slots=True)
class CourseList:
    courses: tuple[Course, ...]
    warning: str | None

    def __iter__(self) -> Iterator[Course]:
        return iter(self.courses)

    def __len__(self) -> int:
        return len(self.courses)


@dataclass(frozen=True, slots=True, repr=False)
class Lesson:
    title: str
    summary: str
    period: str
    topics: bool


Kind = Literal["assignment", "notice", "post", "video", "file"]


@dataclass(frozen=True, slots=True)
class Activity:
    id: str
    key: str
    restricted: bool
    course_id: str
    course: str = field(repr=False)
    name: str = field(repr=False)
    week: str = field(repr=False)
    type: Kind
    sequence: tuple[int, int] | None = None
    lesson: Lesson | None = None
    post_number: str | None = None

    @property
    def kind(self) -> Kind:
        return self.type


@dataclass(frozen=True, slots=True)
class BoardCount:
    course_id: str
    label: str
    count: int


@dataclass(frozen=True, slots=True)
class Classroom:
    activities: tuple[Activity, ...]
    boards: tuple[BoardCount, ...]
    warning: str | None


@dataclass(frozen=True, slots=True)
class Attachment:
    id: str
    name: str = field(repr=False)
    kind: Literal["instructor", "submission", "notice"]


@dataclass(frozen=True, slots=True, repr=False)
class Detail:
    title: str
    body: str
    date: str
    deadline: str | None
    submission_status: str | None
    attachments: tuple[Attachment, ...]
    omitted_links: int


@dataclass(frozen=True, slots=True)
class FileMetadata:
    content_length: int | None
    content_type: str | None


@dataclass(frozen=True, slots=True)
class Receipt:
    bytes: int
    sha256: str


@final
class LearnUsClient:
    """Blocking Rust client. Use as a context manager. Cancellation is terminal."""

    __slots__ = ("_client",)
    _client: NativeClient

    def __init__(
        self,
        *,
        session: Session | None = None,
        max_pages: int = 50,
        max_file_bytes: int = 512 * 1024 * 1024,
    ):
        if session is not Session.SYNTHETIC:
            raise AuthenticationError("auth")
        try:
            self._client = _call(NativeClient.synthetic, max_pages, max_file_bytes)
        except OverflowError:
            raise InvalidError("invalid") from None

    @classmethod
    def replay(cls, fixture: bytes) -> LearnUsClient:
        """Read a UTF-8 v1 synthetic page fixture in memory. No network fallback."""
        instance = cls.__new__(cls)
        instance._client = _call(NativeClient.replay, fixture)
        return instance

    @classmethod
    def synthetic(
        cls, *, max_pages: int = 50, max_file_bytes: int = 512 * 1024 * 1024
    ) -> LearnUsClient:
        """Open the bundled example with no socket or external file access."""
        return cls(
            session=Session.SYNTHETIC,
            max_pages=max_pages,
            max_file_bytes=max_file_bytes,
        )

    def check_session(self) -> None:
        """Check the dashboard once without caching discovery or reading history."""
        _call(self._client.check_session)

    def courses(self, filters: CourseFilter = CourseFilter()) -> CourseList:
        """Refresh discovery and drop stale activity references."""
        data = json.loads(_call(self._client.courses, filters.semester))
        return CourseList(tuple(Course(**c) for c in data["courses"]), data["warning"])

    def classroom(self, course_id: str) -> Classroom:
        """Read activities and board counts for a discovered course."""
        data = json.loads(_call(self._client.classroom, course_id))
        items = []
        for row in data["activities"]:
            if "lesson" in row:
                row["lesson"] = Lesson(**row["lesson"])
            if "sequence" in row:
                row["sequence"] = tuple(row["sequence"])
            items.append(Activity(**row))
        return Classroom(
            tuple(items),
            tuple(BoardCount(**b) for b in data["boards"]),
            data["warning"],
        )

    def detail(
        self, key: str, *, attachments: bool = True, submissions: bool = False
    ) -> Detail:
        """Read a discovered activity. Own submissions require explicit opt-in."""
        data = json.loads(_call(self._client.detail, key, attachments, submissions))
        data["attachments"] = tuple(Attachment(**a) for a in data["attachments"])
        return Detail(**data)

    def metadata(self, key: str, attachment: str | None = None) -> FileMetadata:
        """Inspect headers. None denotes unknown size or type."""
        return FileMetadata(**json.loads(_call(self._client.metadata, key, attachment)))

    def stream(
        self,
        key: str,
        callback: Callable[[bytes], object],
        *,
        attachment: str | None = None,
    ) -> Receipt:
        """Pass chunks to callback. Return values are ignored. Raise on write failure."""
        return Receipt(
            **json.loads(_call(self._client.stream, key, callback, attachment))
        )

    def cancel(self) -> None:
        self._client.cancel()

    def close(self) -> None:
        self._client.close()

    def __enter__(self) -> LearnUsClient:
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        tb: TracebackType | None,
    ) -> None:
        self.close()
