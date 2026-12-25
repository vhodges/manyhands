---
id: 01M9X6CY9N3XSAMBWYBRKK6PDZ
item_id: 01M9T45N96V5YN208S6W41DTYJ
created_at: 2026-12-15T15:51:13.660762645Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fixed the re-review finding 01M9X5YBJ4VB0N26HCR9EV73XK (commit 6e85c2df, src/skills.rs state_of).

- state_of now reads symlink_metadata of the skill's own entry first: a directory is walked; a file, a symlink (dangling or to a directory) or any other non-directory entry is `differs` without being followed; NotFound is `missing`; any other metadata error is returned. install already removed a non-directory or link entry with remove_file, so the link's target is untouched and a real directory takes its place.
- Regression: skills::tests::install_keeps_siblings_and_replaces_a_skill_holding_a_link now also covers a root regular file, a root link to a directory holding identical files, and a dangling root link. Each is `differs`, then `current` after install, the entry is a real directory, and the link target's SKILL.md is unchanged.

Checks, through devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo fmt --check clean; cargo check --all-features --locked clean; cargo clippy --all-targets --all-features --locked -- -D warnings clean; --lib skills:: (4 tests, including the repository drift guard) pass. Earlier --bin catalog, --test cli skills/inventory/help and --test mutation_contract every_ results stand: nothing they cover changed. Not run: the fast tier as a whole, any SSH target (no SSH path changed). No test skipped for the sandbox; no src/factory/ or factory/agent/queue verb changed.

Next: review again. Follow-ups for a person to file: a skills install line in the getting-started skill; a Windows check of --scope user.

— implementer, implementer, Hopper