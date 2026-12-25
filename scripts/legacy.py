"""Build a private, temporary baseline harness without checking in Archive sources."""

import hashlib
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE_DIGEST = "f8b12c1d8affdd2fa7b1cb792dc76f63960df2452aec857a21bb9fd863468b57"


def baseline(archive: Path, revision: str) -> list[str]:
    """Identify the pinned inputs without publishing private repository references."""
    if revision != "HEAD" and not re.fullmatch("[0-9a-f]{40}", revision):
        raise ValueError("Supply a full baseline commit ID or HEAD")
    digest = hashlib.sha256()
    sources = []
    for name in (
        "src/learnus.rs",
        "src/engine.rs",
        "src/learnus/terms.rs",
        "Cargo.toml",
        "Cargo.lock",
    ):
        try:
            data = subprocess.check_output(
                ["git", "show", f"{revision}:desktop/src-tauri/{name}"],
                cwd=archive,
                stderr=subprocess.PIPE,
            )
        except subprocess.CalledProcessError:
            raise ValueError("Incomplete original Archive baseline") from None
        digest.update(len(data).to_bytes(8, "big"))
        digest.update(data)
        sources.append(data.decode("utf8"))
    if digest.hexdigest() != SOURCE_DIGEST:
        raise ValueError("Use the matching original Archive baseline revision")
    return sources


def build(archive: Path, revision: str = "HEAD") -> Path:
    original, engine, terms, cargo, lock = baseline(archive, revision)
    # Keep unmodified parser functions and orchestration. Replace HTTP with
    # the exact same fixture responder as Core and omit all unrelated app code.
    base = ROOT / ".work" / "baseline"
    src = base / "src"
    (src / "learnus").mkdir(parents=True, exist_ok=True)
    core = ROOT / "crates" / "learnus-core"

    def save(name: str, text: str) -> None:
        (src / name).write_text(text, encoding="utf8")

    parser = original[: original.index("// Prefer an explicit download")].replace(
        "pub(crate) mod vod;", ""
    )
    parser += """
pub struct Session;
impl Session {
    pub fn html(&self,url:&Url,control:&Control)->Result<String>{
        page_text(crate::synthetic::response(&Method::GET,url)?,control)
    }
"""
    parser += original[
        original.index("    pub fn home_courses") : original.index(
            "#[cfg(test)]\nmod tests"
        )
    ]
    save("learnus.rs", parser.replace("backoff, digest", "digest"))
    save("learnus/terms.rs", terms.split("#[cfg(test)]")[0])
    save(
        "engine.rs",
        engine[: engine.index("impl From<rusqlite")]
        + engine[
            engine.index("#[derive(Clone, Default)]") : engine.index("pub fn backoff")
        ],
    )
    shutil.copy2(core / "src" / "synthetic.rs", src / "synthetic.rs")
    shutil.copytree(core / "fixtures", base / "fixtures", dirs_exist_ok=True)
    runner = (core / "examples" / "measure.rs").read_text(encoding="utf8")
    runner = runner.replace(
        "use learnus_core::*;",
        """#![allow(dead_code, unused_imports)]
mod learnus;
mod engine;
mod synthetic;
use engine::{Fault,Result,Control};""",
    )
    runner = (
        runner[: runner.index("    let client")]
        + """
    let client=Control::default();
    let session=learnus::Session;
    let run=||{
        let (list,warning)=session.with_history(session.home_courses(&client).unwrap(),&client).unwrap();
        let room=session.plan(&list[0],&client).unwrap();
        let a=&room.items[1];
        let task=learnus::detail(a,&session.html(&a.url,&client).unwrap(),true,false).unwrap();
        assert_eq!((list.len(),room.items.len(),task.attachments.len()),(4,7,1));
        black_box((list,room,task,warning));
    };
"""
        + runner[runner.index("    for _ in 0..warmup") :]
    )
    save("main.rs", runner)
    deps = [
        "reqwest",
        "scraper",
        "serde",
        "sha2",
        "unicode-normalization",
        "serde_json",
        "percent-encoding",
    ]
    manifest = '[workspace]\n[package]\nname="legacy-measure"\nversion="0.0.0"\nedition="2024"\npublish=false\n[dependencies]\nhttp="1"\n'
    for line in cargo.split("[dependencies]\n", 1)[1].splitlines():
        if line.partition(" = ")[0] in deps:
            manifest += line + "\n"
    (base / "Cargo.toml").write_text(manifest, encoding="utf8")
    (base / "Cargo.lock").write_text(lock, encoding="utf8")
    subprocess.run(
        ["cargo", "build", "--release", "--target-dir", str(ROOT / "target")],
        cwd=base,
        check=True,
    )
    return ROOT / "target" / "release" / "legacy-measure"
