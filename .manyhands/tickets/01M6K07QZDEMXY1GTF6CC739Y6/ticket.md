---
slug: vh-7ezxq
queue: implementation
priority: 12
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-14T15:24:23Z
id: 01M6K07QZDEMXY1GTF6CC739Y6
title: 'Flaky test: closure::checkpoint::tests::changed_identity_at_the_hook_is_external_change'
type: defect
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
This `--lib` test failed twice during C5, on loaded machines, and passed on every rerun alone and in full runs (ledger, Part B and Task 13 sections). The two records it compares print identically but compare unequal, likely a timing field that `Debug` doesn't show. C5 changed no code it covers.

Expected: the test compares what it means to, independent of timing, and the cause is named.

Acceptance: the cause found, fixed in the test or the code, and the test stable under load.

Found by Wave 03 C5 (ticket 01M4CC0VMXTNXNH78C11DYXS8H). Evidence: docs/RFC/cli-contract.md, "C5 evidence and known limits", follow-up list; and docs/plans/2026-10-31-wave-03-cli-05-completion-and-polling-execution.md (C5 execution ledger).

Decided (owner, 2026-12-14): the change is to the test or its fixture only, so the `ticket_closure` SSH target that AGENTS.md's path table selects for `src/repository/closure/` is waived: run the `repository::closure::checkpoint` lib tests by name. If the fix has to change code outside the tests, the waiver does not hold: say so in the review-ready comment. A likely cause to confirm first: the test compares `f.reload(&r)` with a record it never reloaded after `Fixture::record` saved it, as commit `806057d3` fixed a sibling test ("Saving the fixture can advance the persisted timestamp").
