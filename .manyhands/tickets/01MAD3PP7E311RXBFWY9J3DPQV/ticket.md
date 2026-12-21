---
slug: vh-qzrw7
id: 01MAD3PP7E311RXBFWY9J3DPQV
title: SSH tests read the fixture's receive updates without settling its audits
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 06 (vh-smwk9, `01MA4X8KCYDNBDSAZKJA9Y6Y05`) with the owner's go-ahead on 2026-12-21 (that Cycle's decision 21).

The SSH test fixture appends a receive update from its helper relay's audit, which can land after the client has its answer; `wait_for_helper_audits()` (`tests/support/ssh_remote.rs`, about line 476) is the barrier that settles it. The SSH-harness targets read `receive_updates()` 307 times (counted on main before Cycle 06's fix), most without the barrier, and assert a count or compare a snapshot right after a client operation returned. On GitHub's Windows runners, once Cycle 06 moved the tests' temporary directory to the faster D: disk, the client sometimes finished first: `remote_synchronization`'s `merge_candidate_publication_stop_at_window_append`, `merge_candidate_publication_stop_at_returned`, `merge_candidate_race_continues_through_appended_publication` and `receiver_expected_old_divergent_race`, and `document_promotion`'s `quality2_r1_distinct_settlement_verified`, failed in Build 50851764064 and 50851769652 (2 receive updates against 3 expected, or a snapshot missing one).

Cycle 06 added the barrier in `tests/remote_synchronization.rs` and `tests/document_promotion/quality.rs` only (decision 21). The same pattern remains in the other SSH targets (`remote_merge_recovery`, `mutation_remote`, `comment_publication`, `cli_remote`, `ticket_closure` and the rest of `document_promotion`), where it has not failed yet.

Expected: either the fixture settles its audits before `receive_updates()` returns (checking the call sites that read during a deliberately held push, such as `cli_remote`'s interruption cases), or each read after a finished operation calls the barrier. Check: the SSH-harness targets whole locally, and a Windows Build run of them.