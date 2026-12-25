---
id: 01M9TNFFR640QRZ4XM7GSNKVT6
item_id: 01M7ABM6E76TATZ5CYF8J4VYGN
created_at: 2026-12-14T16:16:54.772436035Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, committed 922b1603 (fix: measure the title-read backoff on the monotonic clock). Changes: src/desktop/services/scheduler/entity.rs (mono() accessor), src/desktop/view/workspace/titles.rs (Tries::Pending holds an Instant; BACKOFF is std Duration 5 s / 30 s; unknown() compares monotonic elapsed), src/desktop/view/repositories_tests/titles.rs (skew coverage; exact-boundary and cap checks kept). Checks via devenv: cargo check --all-features --locked ok; cargo fmt --check ok; cargo clippy --all-targets --all-features --locked -D warnings ok; MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --bin manyhands titles -> 5 passed (backoff_between_tries, titles_of_what_is_not_shared among them). Not run: SSH tier (no touched path selects it), fast tier (not mine). Merge-tree not checked: no main fetch in factory. Follow-up idea, not done: no notify is scheduled at the interval's end, so a retry waits for the next scheduler notify.

— implementer, implementer, Hopper