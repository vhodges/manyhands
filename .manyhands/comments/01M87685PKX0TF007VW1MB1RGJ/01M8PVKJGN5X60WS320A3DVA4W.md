---
id: 01M8PVKJGN5X60WS320A3DVA4W
item_id: 01M87685PKX0TF007VW1MB1RGJ
created_at: 2026-11-30T18:31:22.156612369Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Follow-on, 2026-11-30, as asked after review-ready: the small commit is in and the test-split ticket is filed. The branch is at `d2df4ee2` (code at `c091f101`, then the ledger).

Commit `c091f101` closes Rulings 15-4 and 15-5. First, `pull_request_failures` no longer fails under load: two retry rows waited on an earlier row's request, which had already ended, and now wait on their own; a stub that holds the reply back showed them fail before the fix and pass after it. Second, `state_label` lost its unused `path` parameter. Third, "Saving…" and "Share with the remote" moved into copy constants. Fourth, two field docs now name a setup cancel that unregistered. Fifth, a duplicate kind conversion was removed. Nothing a person sees changed. Checks: the named tests and the four static gates passed, and a review approved the commit with 4 Minor findings and nothing more serious. One Minor is `format!("Share with {remote}")` in `view/lifecycle/outcome.rs`, still inline; that code predates this branch.

The desktop binary's whole suite ran again at `c091f101`: 2,062 passed and 3 failed. `pull_request_failures` passed under load. The three failures are the known scheduler load flakes, and each passes alone from the same build.

Follow-on ticket: vh-dbkt0, "Split the lifecycle dialog's canned-answer tests into model tables" (`techdebt`, open, depends on this ticket). It covers `pull_request_outcomes` (about 337 s) and `pull_request_failures`.

Next: your review. After approval, I'll ask which status the ticket should end with, then prepare the close and show you the preview.