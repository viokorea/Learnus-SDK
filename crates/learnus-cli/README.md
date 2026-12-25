# learnus

Read-only offline inspector backed by the same Rust client as LearnUs Archive.
Use only your own authorized materials for personal backup. Do not redistribute
course content. The MIT license applies to SDK code.

Install from a reviewed checkout with `cargo install --locked --path crates/learnus-cli`.
Standalone school sign-in is unavailable. No cookies, passwords or URLs are accepted.

```sh
learnus doctor
learnus --synthetic check
learnus --synthetic --json courses --semester 2026-2
learnus --synthetic course 42
learnus --synthetic detail 42:a:21 --submissions
learnus --synthetic metadata 42:f:20
learnus --synthetic verify 42:f:20
learnus --replay --json detail 8:a:80 < crates/learnus-core/fixtures/synthetic/replay.json
```

`verify` hashes permitted bytes without saving them. With `--json`, operations
print one object, including `{"error":"restricted"}` on a denied file. Expected
operation failures exit with code 2. A write failure exits with code 1.
An optional `warning` means some results are incomplete. Run `learnus --help` for options.
