---
id: 01M9TMC01VPGKAQ463YEY7YSKY
item_id: 01M7ABM6E76TATZ5CYF8J4VYGN
created_at: 2026-12-14T15:57:31.850675636Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, committed (fix: back off the retries that name an unshared item). Changes: src/desktop/view/workspace/titles.rs (backoff, injected scheduler clock, no sleeps), repositories_tests/titles.rs, K-3 text in docs/Cycles/wave-04-cycle-03a-repositories.md (cap still 3). Checks, all through devenv: cargo check --all-features --locked ok; cargo clippy --all-targets --all-features --locked -D warnings ok; cargo fmt applied; cargo test --all-features --locked --bin manyhands titles -> backoff_between_tries and titles_of_what_is_not_shared pass (5 matched, all ok). Not run: the SSH tier (no touched path selects it) and the fast tier (not mine). Sandbox tests skipped via MANYHANDS_REQUIRE_SANDBOX=0 where relevant. Note: the titles_of_what_is_not_shared journey uses a real-repo fixture. Follow-up idea, not done: a notify is not scheduled at the interval's end, so the next try waits for the next scheduler notify (polls and ticks notify often).

— implementer, implementer, Hamilton