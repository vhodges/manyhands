---
id: 01M9TKCRMT6CYSY04YRKTHTF1C
item_id: 01M9T47MZME0WYWYZYV59Q8NEE
created_at: 2026-12-14T15:40:28.458947847Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. Cause: after a stop with a run in flight, the drain waited for the run to report, ticked once to carry its end and publish, then waited again for the next tick before seeing nothing in flight. Fix: `Dispatcher::run` now exits right after a tick when a stop is pending and no run is at `running` (src/factory/dispatcher.rs). RFC: amended the `factory stop --now` paragraph (docs/RFC/implementation-queues.md) with exit-at-once and that a stopped run keeps its ticket and worker record. Skill: `factory stop` text updated in skills/ and .agents/skills/ copies (identical).

Checks: new test `factory::run_tests::the_tick_with_runs` (row "a stop with a run in flight ends the dispatcher once the run's end is carried, not at the next tick") failed without the fix and passes with it; the rest of that table passed in the same run. `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` are clean (fmt applied after the test run; formatting only). Not run: the fast tier and SSH targets (no SSH path touched: src/factory/ only, so none selected by the Development table). The ticket changes src/factory/, so its factory tests should be run outside the factory before approval; the sandbox tests were not run here.

Next: review.

— implementer, implementer, Hopper