# Extraction baseline · 2026-12-25

Read-only remote branch check matched both clean private worktrees. No application Git history, user archive or login material is part of this repository.

| Upstream | Windows x64, rustc 1.100.1, cargo test --locked --lib |
|---|---|
| Windows baseline | 155 passed, 3 ignored |
| macOS port baseline | 155 passed, 3 ignored |

The two trees have identical learnus.rs, learnus/{terms,vod}.rs, login.rs, login/state.rs, backup/boards.rs and engine.rs. Platform changes include native MP4 handling, catalog and Drive paths, folder selection and remuxing. Running the Mac branch on Windows does not exercise macOS cfg blocks. Live flags stay off. Ignore local sample and two external media tool tests by default.

## Calls and invariants

- The worker calls login::interactive / login::state, isolated WebView → scoped jar → Session::home_courses → dashboard. Session refresh uses the same validation. No password flow in the SDK.
- backup::discover → with_history → term merge. The archive directory and journal validate term strings using rank and valid. Preserve calendar codes, explicit 비교과/기타, numeric IDs as strings and the original ordering.
- backup::scan and backup::boards → plan → class_page → announcements across pages. Keep board labels, counts and warnings. Course JSON omits URL. Description key remains course:tag:id. Journal, manifest, catalog and Drive depend on its exact serde names including type and absent optional fields.
- inspection, boards and transfer call detail, known_size, page_text, resource_download and link_id. Keep optional submissions, ETag revalidation, attachment identity and text rendering. App-only VOD, FFmpeg, storage, scheduler, OAuth, Drive and DB errors stay outside Core.
- The Python predecessor has no role in runtime parsing. The two native worktrees serve as compatibility consumers. Keep local dependency pinned while publication and rights review are outstanding.

## Safety boundary

At baseline the tests used only synthetic enrollment and file data, local loopback HTTP and temporary profiles. A school login, authorization to store a particular file, permission to redistribute extracted code and package publication are separate decisions. See [the subsequent verification](VERIFICATION.md) for the owner-approved code license and the scope of the one isolated login check.
