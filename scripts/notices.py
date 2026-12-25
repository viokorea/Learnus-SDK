"""Inventory locked build and runtime dependencies across candidate targets."""

from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import re
import subprocess
import sys
import time
import zipfile
from contextlib import closing
from pathlib import Path
from typing import Any

from artifacts import OUT, ROOT, scan

TARGETS = {
    "Windows": "x86_64-pc-windows-msvc",
    "Linux": "x86_64-unknown-linux-gnu",
    "macOS": "aarch64-apple-darwin",
}
PYTHON_NOTICE = ROOT / "crates/learnus-python/THIRD_PARTY_NOTICES.txt"


def verify_sources(entries: dict[str, dict[str, Any]]) -> None:
    """Opt-in public registry check of the source links distributed with the SDK."""
    if sys.version_info < (3, 11):
        import tomli as tomllib
    else:
        import tomllib

    lock = tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))
    hashes = {
        f"{p['name']}-{p['version']}": p["checksum"]
        for p in lock["package"]
        if p.get("source") == "registry+https://github.com/rust-lang/crates.io-index"
    }
    agents = {
        "User-Agent": "LearnUs-SDK-release-review (https://github.com/viokorea/Learnus-SDK)"
    }
    limit = 8 * 1024 * 1024
    for key, pkg in sorted(entries.items()):
        if pkg["license"] != "MPL-2.0":
            continue
        name = pkg["name"]
        path = f"/api/v1/crates/{name}/{pkg['version']}/download"
        location = f"/crates/{name}/{key}.crate"
        with closing(http.client.HTTPSConnection("crates.io", timeout=15)) as registry:
            registry.request("GET", path, headers=agents)
            response = registry.getresponse()
            if (
                response.status not in (301, 302, 303, 307, 308)
                or response.getheader("Location")
                != "https://static.crates.io" + location
            ):
                raise ValueError(f"Review source link for {key}")
        with closing(
            http.client.HTTPSConnection("static.crates.io", timeout=15)
        ) as static:
            static.request("GET", location, headers=agents)
            response = static.getresponse()
            if response.status != 200:
                raise ValueError(f"Source unavailable for {key}")
            blob = response.read(limit + 1)
        if len(blob) > limit or hashlib.sha256(blob).hexdigest() != hashes[key]:
            raise ValueError(f"Review source checksum for {key}")
        print(key, hashes[key])
        time.sleep(1)


def wheel_notices(archive: Path) -> str:
    """Include the inventory and each distinct notice in standalone Python installs."""
    with zipfile.ZipFile(archive) as z:
        inventory = z.read("THIRD_PARTY.md").decode("utf-8")
        texts: dict[str, list[str]] = {}
        for name in sorted(z.namelist()):
            if name == "THIRD_PARTY.md":
                continue
            original = z.read(name).decode("utf-8")
            text = "\n".join(line.rstrip() for line in original.splitlines()).strip()
            if not text or "\x00" in text:
                raise ValueError("Unexpected license text")
            texts.setdefault(text, []).append(name)
    parts = [
        "LearnUs SDK third-party notices",
        (
            "Generated from the locked dependencies. Includes build tools and other "
            "targets. Identical texts appear together with all originating file names."
        ),
        inventory.rstrip(),
    ]
    for text, files in texts.items():
        parts.extend(["=" * 72 + "\n" + "\n".join(files), text])
    return "\n\n".join(parts) + "\n"


def packages() -> dict[str, dict[str, Any]]:
    inventory: dict[str, dict[str, Any]] = {}
    for label, target in TARGETS.items():
        data = json.loads(
            subprocess.check_output(
                [
                    "cargo",
                    "metadata",
                    "--locked",
                    "--format-version",
                    "1",
                    "--filter-platform",
                    target,
                ],
                cwd=ROOT,
            )
        )
        graph = {n["id"]: n for n in data["resolve"]["nodes"]}
        pending = list(data["workspace_members"])
        seen = set()
        while pending:
            pkg = pending.pop()
            if pkg in seen:
                continue
            seen.add(pkg)
            for dep in graph[pkg]["deps"]:
                if any(k["kind"] != "dev" for k in dep["dep_kinds"]):
                    pending.append(dep["pkg"])
        for p in data["packages"]:
            if p["id"] not in seen or p["id"] in data["workspace_members"]:
                continue
            if not p["source"].startswith("registry+"):
                raise RuntimeError("Non-registry dependency")
            key = f"{p['name']}-{p['version']}"
            item = inventory.setdefault(key, {**p, "platforms": []})
            item["platforms"].append(label)
    return inventory


def add(z: zipfile.ZipFile, path: str, data: bytes) -> None:
    info = zipfile.ZipInfo(path)
    info.create_system = 3
    info.external_attr = 0o100644 << 16
    z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    parser.add_argument(
        "--verify-sources",
        action="store_true",
        help="Fetch and hash the unmodified MPL crates from crates.io",
    )
    args = parser.parse_args()
    entries = packages()
    OUT.mkdir(exist_ok=True)
    dest = OUT / "third-party-notices.zip"
    lines = [
        "# Third-party review inventory",
        "",
        "Generated by `python scripts/notices.py` from Cargo.lock. Includes normal and build edges across the workspace. Some crates are build-only. Target columns describe dependency resolution. Binary composition needs separate review.",
        "The notice archive preserves named license, copyright and notice files, including nested vendor directories. File counts exclude supplements. Review missing files, license choices and exceptions before publication. MIT covers the SDK's own code.",
        "",
        "| Crate | Declared terms | Targets | Files |",
        "|---|---|---|---|",
    ]
    missing = []
    nested = []
    sources = []
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as z:
        for key in sorted(entries):
            entry = entries[key]
            root = Path(entry["manifest_path"]).parent
            source = f"https://crates.io/crates/{entry['name']}/{entry['version']}"
            found = []
            for item in sorted(
                root.rglob("*"), key=lambda f: f.relative_to(root).as_posix()
            ):
                if item.is_file() and re.match(
                    r"(?i)^(licen[cs]e|notice|copyright|copying|unlicen[sc]e|patents|third[-_]?party[-_](?:notice|licen))",
                    item.name,
                ):
                    if item.is_symlink() or not item.resolve().is_relative_to(
                        root.resolve()
                    ):
                        raise ValueError("Unexpected license file link")
                    relative = item.relative_to(root).as_posix()
                    add(z, key + "/" + relative, item.read_bytes())
                    found.append(relative)
                    if item.parent != root:
                        nested.append(f"- `{key}/{relative}`")
            if not any("/" not in item for item in found):
                missing.append(key)
                if key == "selectors-0.41.0" and entry["license"] == "MPL-2.0":
                    license_path = (
                        Path(entries["cssparser-0.38.0"]["manifest_path"]).parent
                        / "LICENSE"
                    )
                    text = license_path.read_bytes()
                    if not text.startswith(b"Mozilla Public License Version 2.0"):
                        raise ValueError("Review MPL source")
                    add(z, key + "/MPL-2.0.txt", text)
            if entry["license"] == "MPL-2.0":
                sources.append(
                    f"- [{key} source](https://crates.io/api/v1/crates/{entry['name']}/{entry['version']}/download)"
                )
            lines.append(
                f"| [{key}]({source}) | {entry['license'] or 'See source'} | {', '.join(entry['platforms'])} | {len(found)} |"
            )
        lines.extend(
            [
                "",
                "## Missing top-level notice files",
                "",
                ", ".join(missing) or "None found.",
                "",
                "The selectors 0.41.0 source header declares MPL 2.0. The archive includes the full MPL 2.0 text from cssparser 0.38.0 as a supplement.",
                "",
                "## Nested notices included",
                "",
                *nested,
                "",
                "## Source for unchanged MPL components",
                "",
                "The following registry archives correspond to the locked versions. Compare them to the checksums in Cargo.lock. Confirm source availability and distribution terms again for any release, including changes to dependencies.",
                "",
                *sources,
                "",
            ]
        )
        content = "\n".join(lines)
        output = ROOT / "docs" / "THIRD_PARTY.md"
        if args.check:
            if output.read_text(encoding="utf8") != content:
                raise ValueError("Outdated inventory. Run python scripts/notices.py")
        else:
            output.write_text(content, encoding="utf8", newline="\n")
        add(z, "THIRD_PARTY.md", content.encode())
    notice = wheel_notices(dest)
    if args.check:
        if PYTHON_NOTICE.read_bytes() != notice.encode("utf-8"):
            raise ValueError("Stale Python notices. Run python scripts/notices.py")
    else:
        PYTHON_NOTICE.write_text(notice, encoding="utf-8", newline="\n")
    print(len(entries), "packages,", len(missing), "without top-level notice file")
    scan(dest)
    if args.verify_sources:
        verify_sources(entries)


if __name__ == "__main__":
    main()
