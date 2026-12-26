---
id: 01MAPKY5D4PTYSS91VEBB36CB1
item_id: 01M4TFGHPG98GCM6TX3B56HJAB
created_at: 2026-12-25T12:48:42.83309469Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented option A (the ticket's recommendation): `stored_relative_path` in `src/repository.rs` refuses a backslash only on Windows (`cfg!(windows)`); on Linux and macOS the name is stored and reported as it is. Commit "fix: store a backslash in a relative path off Windows".

Tests (tests/discovery_rebuild.rs): the pinned test `diagnostic_persistence_does_not_rewrite_literal_unix_backslashes` now states the rule: with `docs/private\name.md` (a symlink) and `docs/plain\name.md` in the tree, refresh succeeds, the problem is reported with its literal path, a later `repository_snapshot` reads the same problems back, and `rebuild_repository` succeeds. `cached_diagnostic_paths_decode_strictly...` now expects a backslash path valid off Windows (still refused on Windows); the `backslash-path` cached-item corruption case is skipped off Windows. The old pinned test failed against the old code by design (it asserted IndexUnavailable).

Checks run (MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check, cargo check --all-features --locked, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: all pass. `cargo test --locked --test e2e`: 5 passed. Area tests for src/repository.rs: `--lib repository::tests` 24 passed; `--test local_authoring` 147 passed; `--test mutation_relationships` 28 passed; plus `--test discovery_rebuild` 80 passed. No tests skipped.

Index portability (the ticket's open check): the index is per machine, so a Unix-written path with a backslash is not read on Windows. Windows behavior is unchanged but was not run here.

Next: review. No follow-ups proposed.

— implementer, Hamilton