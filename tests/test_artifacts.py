"""Exercise rejection paths without including secrets, host paths or real archives."""

import importlib.util
import stat
import tarfile
import zipfile
from pathlib import Path

import pytest

spec = importlib.util.spec_from_file_location(
    "candidate_artifacts", Path(__file__).resolve().parents[1] / "scripts/artifacts.py"
)
assert spec is not None and spec.loader is not None
artifacts = importlib.util.module_from_spec(spec)
spec.loader.exec_module(artifacts)


@pytest.mark.parametrize(
    "name",
    [
        "../escape",
        "src/../file.rs",
        "./local",
        "/absolute",
        "C:/untrusted",
        "a\\file",
        "src:file",
        ".env.production",
        "src-tauri/hidden",
        "desktop/oauth",
        "secret.sqlite",
        "private.key",
        "pkg/aux.txt",
        "path/segment. /file",
        "split\nlog",
    ],
)
def test_unsafe_member(name: str) -> None:
    with pytest.raises(ValueError):
        artifacts.validate(name, b"example")


def test_windows_names_are_checked_at_every_depth() -> None:
    for name in (
        "CON",
        "Aux .data",
        "CONIN$",
        "lpt²",
        "COM3.txt",
        "x*y",
        "a|b",
        "x?y",
        'a"b',
        "<a>",
    ):
        with pytest.raises(ValueError):
            artifacts.validate_name(f"package/{name}/safe.txt")
    for name in ("auxiliary", "connection", "LPT10", "COM10.txt"):
        artifacts.validate_name(f"package/{name}/safe.txt")


def test_path_and_credential_scans_are_silent() -> None:
    sample = "demonstration"
    for prefix in [
        "C:" + "/Users/",
        "/" + "home/",
        "path+" + "file:/",
        "authorization: " + "Bearer ",
        '"refresh_token"' + ': "',
        "MoodleSession" + "=",
    ]:
        value = prefix + sample + "/"
        for encoding in ["utf-8", "utf-16le"]:
            with pytest.raises(ValueError) as e:
                artifacts.validate("article.txt", value.encode(encoding))
            assert sample not in str(e.value)


def test_links_and_case_collisions(tmp_path: Path) -> None:
    link = tmp_path / "link.tar.gz"
    with tarfile.open(link, mode="w:gz") as tar:
        info = tarfile.TarInfo("redirect")
        info.type = tarfile.SYMTYPE
        info.linkname = "other"
        tar.addfile(info)
    with pytest.raises(ValueError):
        artifacts.scan(link)
    for case in ("link", "duplicate"):
        path = tmp_path / f"{case}.zip"
        with zipfile.ZipFile(path, "w") as z:
            z.writestr("one", b"x")
            extra = zipfile.ZipInfo("ONE" if case == "duplicate" else "other")
            if case == "link":
                extra.create_system = 3
                extra.external_attr = (stat.S_IFLNK | 0o777) << 16
            z.writestr(extra, b"one")
        with pytest.raises(ValueError):
            artifacts.scan(path)


def test_record_membership_and_hash() -> None:
    data = b"ok"
    record = "pkg-0.1.dist-info/RECORD"
    line = f"pkg/file,{artifacts.digest(data)},2\n{record},,\n".encode()
    files = {"pkg/file": data, record: line}
    assert artifacts.records(files) == record
    with pytest.raises(ValueError):
        artifacts.records({**files, "extra": b"added"})
    with pytest.raises(ValueError):
        artifacts.records({**files, "pkg/file": b"no"})
    with pytest.raises(ValueError):
        artifacts.records({**files, record: b"\n"})
