---
id: 01MASWWNRMQV6YA10C1AQD7FGE
item_id: 01M99366QXBNY4GFZB2AHNQTM9
created_at: 2026-12-26T19:22:54.7216543Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, in two commits on the branch. Cause as the ticket reads it. A merged document edited again kept `remotely_deleted` (branch gone, row `observed_published`, last tip recorded), and the main-holds-content proof fails once there is an edit.

Decision (the ticket's two options): item sync publishes directly, no poll settling of the row. Rule, in both places: the remote branch is recorded deleted, the primary holds every commit recorded as published on it, and the local branch is strictly past the last one. Then it is not a deletion. A branch deleted while it held commits the primary lacks (and a squash merge, which holds content but not the commits) still reads `remotely_deleted`, as before. Ambiguous or unknown push evidence still refuses.

Changes: `poll.rs` adds `PollTrackingState::RemotelyDeletedAt(tip)` and `edited_after_merge`, after `completed_deleted_context`, giving `Unpublished`. `sync.rs` adds `edited_after_merge` over `republish_evidence_in`; when true, the publication evidence reads `NeverPublished` and the push-absence boundary is dropped, so the normal publish-into-absence path runs.

Tests: `repository::remote::poll::tests::a_merged_document_edited_since_reads_unpublished_not_deleted` (merged and edited gives unpublished; deleted with commits the primary lacks gives remotely_deleted; merged and not edited gives promoted); `repository::remote::sync::tests::a_merged_then_edited_branch_is_no_deletion_for_synchronization` (registry rows seeded, the library has no local-remote transport: only SSH); desktop `desktop::model::polling::entry::tests::dispositions_listed` extended (Unpublished line offers Share, not the deletion words).

Checks: cargo fmt --check, cargo check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh, desktop release lint: all pass. `cargo test --locked --test e2e`, `--lib repository::remote::` (511 passed) and `--bin manyhands desktop::model::polling` (31 passed): all pass, run with MANYHANDS_REQUIRE_SANDBOX=0. Not run: the SSH-harness targets of the area (remote_*, mutation_remote and cli_remote filters), which cannot start in the worker sandbox, and no new SSH case was added as the ticket says. So item sync's actual publish after a merge is covered by the unit test of the rule and by reading the flow, not by an end-to-end run: worth a `mutation_remote` `local_sync` / `c4_merging_` and `remote_synchronization` run outside the factory.

Follow-up, not done: the sharing skill's note on `remotely_deleted` after a merge could mention the edited-after-merge case. Next: review.

— implementer, Hamilton