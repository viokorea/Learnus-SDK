"""Offline review of the current SDK checkout, its source snapshot and package checks."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

from artifacts import OUT, ROOT, members, validate, validate_name
from finalize import BUNDLE, MANIFEST, SOURCE, check, git


def tree(revision: str) -> dict[str, str]:
    entries = subprocess.check_output(
        ["git", "ls-tree", "-rz", "--full-tree", revision], cwd=ROOT
    )
    files = {}
    for entry in entries.split(b"\0"):
        if not entry:
            continue
        metadata, path = entry.split(b"\t", 1)
        mode, kind, digest = metadata.decode("ascii").split()
        if mode not in {"100644", "100755"} or kind != "blob":
            raise ValueError("Unexpected SDK source mode")
        name = path.decode("utf-8")
        validate_name(name)
        files[name] = digest
    return files


def inspect_history() -> None:
    """Inspect paths, unique file contents and commit messages reachable from HEAD."""
    if git("rev-parse", "--is-shallow-repository") != "false":
        raise ValueError("Review history in a full SDK checkout")
    revisions = git("rev-list", "HEAD").splitlines()
    scanned: set[str] = set()
    with subprocess.Popen(
        ["git", "cat-file", "--batch"],
        cwd=ROOT,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    ) as proc:
        if proc.stdin is None or proc.stdout is None:
            raise RuntimeError("Cannot inspect Git objects")
        for rev in revisions:
            hashes = set(tree(rev).values())
            for oid in [rev, *sorted(hashes - scanned)]:
                proc.stdin.write(oid.encode("ascii") + b"\n")
                proc.stdin.flush()
                actual, kind, size = proc.stdout.readline().decode("ascii").split()
                expected = "commit" if oid == rev else "blob"
                if actual != oid or kind != expected or int(size) > 32 * 1024 * 1024:
                    raise ValueError("Unexpected Git object or excessive size")
                data = proc.stdout.read(int(size))
                if len(data) != int(size) or proc.stdout.read(1) != b"\n":
                    raise ValueError("Incomplete Git response")
                if kind == "commit":
                    data = data.partition(b"\n\n")[2]
                validate(oid, data)
            scanned.update(hashes)
        proc.stdin.close()
        if proc.wait() != 0:
            raise RuntimeError("Git object inspection failed")
    print(len(revisions), "commit messages and", len(scanned), "unique blobs checked")


def compare_snapshot(folder: Path) -> None:
    """Compare every source file with the exact, committed bytes without checkout filters."""
    manifest = json.loads((folder / MANIFEST).read_bytes())
    head = git("rev-parse", "HEAD")
    if (
        manifest["source_revision"] != head
        or manifest["core_tree"] != git("rev-parse", "HEAD:crates/learnus-core")
        or not re.fullmatch("[0-9a-f]{40}", manifest["cargo_revision"])
        or git("rev-parse", manifest["cargo_revision"] + ":crates")
        != git("rev-parse", "HEAD:crates")
    ):
        raise ValueError("Candidate does not match the current checkout")
    expected = tree(head)
    total = len(expected)
    with tarfile.open(folder / SOURCE, "r:gz") as archive:
        for member in archive:
            if member.isdir():
                continue
            root, _, name = member.name.partition("/")
            if root != "Learnus-SDK" or not member.isfile() or name not in expected:
                raise ValueError("Unexpected source member")
            original = subprocess.check_output(
                ["git", "cat-file", "blob", expected.pop(name)], cwd=ROOT
            )
            stream = archive.extractfile(member)
            if (
                stream is None
                or member.size != len(original)
                or stream.read() != original
            ):
                raise ValueError("Snapshot differs from the committed source")
    if expected:
        raise ValueError("Snapshot missing tracked files")
    print(total, "source files equal to committed blobs")


def reject_changes(folder: Path) -> None:
    """Change one copy at a time. Never mutate the original artifacts."""
    check(folder, False)
    with zipfile.ZipFile(folder / BUNDLE) as archive:
        files = members(archive)
    with tempfile.TemporaryDirectory(prefix="learnus-review-check-") as tmp:
        stage = Path(tmp)
        for name, data in files.items():
            (stage / name).write_bytes(data)
        check(stage, False)
        for name, data in files.items():
            path = stage / name
            for missing in (True, False):
                if missing:
                    path.unlink()
                else:
                    path.write_bytes(data + b"x")
                try:
                    check(stage, False)
                except (ValueError, FileNotFoundError):
                    pass
                else:
                    raise ValueError("A missing or modified member escaped validation")
                path.write_bytes(data)
        check(stage, False)
    print(len(files), "missing and", len(files), "altered member cases rejected")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, default=OUT)
    parser.add_argument(
        "--history", action="store_true", help="Require full Git history"
    )
    args = parser.parse_args()
    if args.history:
        inspect_history()
    reject_changes(args.directory)
    compare_snapshot(args.directory)
