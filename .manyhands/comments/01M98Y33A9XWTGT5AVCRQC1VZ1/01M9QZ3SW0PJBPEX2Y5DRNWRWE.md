---
id: 01M9QZ3SW0PJBPEX2Y5DRNWRWE
item_id: 01M98Y33A9XWTGT5AVCRQC1VZ1
created_at: 2026-12-13T15:07:34.67590336Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fix: the human `comment list` (src/bin/manyhands-cli/human.rs) now indents at most 8 reply levels (COMMENT_INDENT_LEVELS); deeper comments keep that indent and print `[depth N] ` before the id, so output is linear in the number of comments. `--json` is unchanged. Also updated the one-line note in .agents/skills/manyhands-comments/SKILL.md.

Tests: new human::tests::content_comment_list_caps_indentation_and_shows_deeper_levels_as_numbers (depths 8, 9, 20000; every line under 200 bytes); the existing indent test still passes.
Ran (all green): `cargo test --bin manyhands-cli content_comment_list` (2 tests); `cargo test --test cli discussion` (16 tests); `cargo check --all-features --locked`; `cargo fmt --check`; `cargo clippy --all-targets --all-features --locked -- -D warnings`. Not run: the full fast tier and SSH tier (change touches only the CLI human renderer, no SSH path); no SSH targets apply.
The new test was written alongside the fix; I did not watch it fail first.

Next: review.

— implementer, implementer, Hopper