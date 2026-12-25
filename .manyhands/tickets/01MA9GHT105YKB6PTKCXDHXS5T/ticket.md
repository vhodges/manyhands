---
slug: vh-tpds8
priority: 10
queue: implementation
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-25T19:32:47Z
id: 01MA9GHT105YKB6PTKCXDHXS5T
title: 'Desktop: a save''s discovery-pending answer is sometimes dropped, so its banner and Resume do not show'
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`) with the owner's go-ahead on 2026-12-20 (that Cycle's decision 24).

Evidence: in Build run 50577753475 (aarch64-apple-darwin, at `2445ef27` on the Cycle 04 branch) `desktop::view::item::edit_tests::save::discovery_pending_offers_resume_in_a_banner` failed at `src/desktop/view/item/edit_save_tests.rs` about 980 (no banner where "Saved on this computer, but the search index is not updated yet. Nothing is lost." is expected) and `desktop::view::lifecycle::lock_gates_tests::a_save_banners_resume_waits_while_locked` at `src/desktop/view/lifecycle/lock_gates_tests.rs` about 531 ("Resume is offered"); both passed on macOS before. Wave 06 Cycle 06's execution ledger records the same "Resume is offered" assertion failing on Linux.

It reproduces on Linux: run the two in one process, `devenv shell -- cargo test --all-features --locked --bin manyhands -- desktop::view::item::edit_tests::save::discovery_pending_offers_resume_in_a_banner desktop::view::lifecycle::lock_gates_tests::a_save_banners_resume_waits_while_locked`, and one of them fails in about half of the runs. The discovery-pending state arises (the tests' earlier checks pass), but the pane holds no answer: the failure message (added in Cycle 04, Task 7e) prints `answer held: None; save run: None; phase: Editing; edit session live: true`. The edit session did not end; the answer was dropped or never taken. A lead, unverified: `follow_registry` in `src/desktop/view/item/saved.rs` (about 236-246).

Why it matters: if a real save's answer can be lost the same way, a person is not told that the search index is behind, and is not offered Resume.

Meanwhile both are retried (up to two) in `.config/nextest.toml`'s regression profile, with this ticket; the entry goes when this is fixed (AGENTS.md).

Expected: find where the answer is lost, test-first with the Linux reproduction; fix it in the product if a real save can lose it, else in the test; remove the retry entry.