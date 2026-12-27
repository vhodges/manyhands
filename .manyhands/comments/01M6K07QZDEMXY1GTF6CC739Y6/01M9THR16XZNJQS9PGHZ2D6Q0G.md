---
id: 01M9THR16XZNJQS9PGHZ2D6Q0G
item_id: 01M6K07QZDEMXY1GTF6CC739Y6
created_at: 2026-12-14T15:11:40.467864117Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Cause (inferred, not reproduced here): `Fixture::record` returned the in-memory record it had just saved, and saving can advance the persisted timestamp, so on a loaded machine `f.reload(&r)` differed from `r` in a field `Debug` does not distinguish. Commit 806057d3 fixed the same pattern in a sibling test.

Fix, test fixture only: `Fixture::record` now returns the record as read back after the save (commit after 6819812c). That covers this test and the other tests that compare `reload(&r)` with `r`. No code outside `checkpoint_tests.rs` changed, so the owner-waived `ticket_closure` target does not apply.

Checks: `cargo test --all-features --locked --lib repository::closure::checkpoint` with MANYHANDS_REQUIRE_SANDBOX=0 gave 47 passed, 0 failed. `cargo check --all-features --locked`, `cargo fmt --check` and `cargo clippy --all-targets --all-features --locked -- -D warnings` all passed. I did not run a load test of the flake. The sandbox-skipping tests are not in this filter.

Next: review.

— implementer, implementer, Hamilton