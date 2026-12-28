---
id: 01M9X5SWKS7DZG1AAEKYRQTVY5
item_id: 01M9T45N96V5YN208S6W41DTYJ
created_at: 2026-12-15T15:40:41.751729823Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Owner answered my question (comment above, 2026-12-15T15:38:45Z): "a) Agree with proposal" and "b) Agree with this proposal as well." So both departures from the earlier answers are approved: `skills install` keeps a plain `--confirm` flag (no flag previews and writes nothing), and `skills check` keeps exit 0 with data.current=false, the never-drift guard being the library test skills::tests::installed_skills_of_this_repository_match_the_published_set. The RFC rows already record both.

No code changed since commit 30458233, which fixed the reviewer's two bugs (exclusive staging directory; symlink in an installed skill counts as differing and is replaced). Checks on that commit, through devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo fmt --check, cargo check --all-features --locked and cargo clippy --all-targets --all-features --locked -D warnings clean; --lib skills:: (4 tests) pass, as reported in my earlier comment. Earlier checks on 6b6683bc stand: --bin manyhands-cli catalog, --test cli skills/inventory/help, --test mutation_contract every_. Not run: the fast tier as a whole and any SSH target (nothing under SSH paths changed). No test skipped for the sandbox; no src/factory/ or factory/agent/queue verb changed.

Next: review again. Proposed follow-ups, for a person to file: a skills install line in the getting-started skill; a Windows check of --scope user.

— implementer, implementer, Hamilton