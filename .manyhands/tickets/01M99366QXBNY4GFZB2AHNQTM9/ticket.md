---
slug: vh-n09rb
queue: implementation
priority: 30
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-26T20:48:37Z
id: 01M99366QXBNY4GFZB2AHNQTM9
title: A merged document edited before its context is retired reads "Its shared copy was deleted"
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Seen 2026-12-07 on a repository at work, in the desktop. A document had been promoted to the main branch, and an agent then edited it again through Manyhands (`document save`). The desktop showed "Its shared copy was deleted." with an offer to republish, although the file was present and fine. A poll and an index rebuild did not change it. The owner found this confusing: what is true is that the document was edited after its merge and the edit has not been shared yet.

## Cause, from reading the code

Not reproduced. Source at main `a48a9cef`. The owner was not sure whether the document's context had been retired before the edit. The message seen fits a context that was not retired, which is the case in a pull-request repository after the merge until someone retires it.

- Manyhands keeps a record per item branch of what it last saw on the remote, in the registry table `remote_context_states` (not the index). Once the document's branch has been shared, its row holds `observed_published` and the last advertised tip.
- When the branch is gone from the remote (in a pull-request repository the forge deletes it at merge), `absent_tracking_state` (`src/repository/remote/poll.rs:253`) reads that evidence as `RemotelyDeleted`. `classify_local_target` (`poll.rs:304`) then asks `completed_deleted_context` (`poll.rs:338`) whether the main branch holds the local branch's content. If it does, the document reads `Promoted` and retirement is offered.
- The agent's save added an edit to the same local branch, `manyhands/document/<id>`. The main branch does not hold that edit, so the proof fails and the disposition stays `RemotelyDeleted`. The desktop words it "Its shared copy was deleted." (`src/desktop/model/activity/copy/states.rs:209`) and offers Republish… (`src/desktop/view/operations/outcomes.rs`). `item sync` of such an item answers `remote_branch_deleted`.
- Every poll reads the same evidence and the same absent branch, and an index rebuild does not touch the registry's remote state, so neither changes the answer.
- A context that was retired first reads correctly, as far as the code shows. A direct-mode close or promote drops the item's rows (`cleanup::retire_context`, `src/repository/cleanup.rs:1013`), and a context with no row reads `NeverPublished` and so `Unpublished` (`fetch_publication_evidence_for`, `src/repository/remote/state.rs:2634`), unless the repository-wide `history_unknown` flag is set. Whether `context retire` and `context cleanup` drop the rows was not checked.

## Expected behaviour

- When an item's remote branch is absent and the main branch holds the last version that was shared, the absence reads as the end of a merge, not a deletion. Edits on top of it read as not shared yet (`Unpublished`), the desktop says so and offers Share, and `item sync` publishes them with no republish.
- A branch deleted on the remote while it held work the main branch never had still reads as deleted, with Republish….

## To decide

- How "the main branch holds the last version that was shared" is proved: the row keeps the last advertised tip, which the republish preview already reads (`src/repository/remote/sync.rs`, about line 8461). After a merge commit or a fast-forward the main branch holds that commit. After a squash merge it holds only its content, which is the same squash case the sharing skill already notes reads `remotely_deleted` once the branch is gone.
- Whether `item sync` may publish such a branch directly, or whether the poll should first settle the row as never published.

## Workaround

Republish the document: Republish… in the desktop, or `item republish`, a confirmed verb. In a pull-request repository the republished branch carries the merged commits under the new edit. After a merge commit or a fast-forward, a new pull request from it shows only the new edit; after a squash merge it carries the pre-squash commits as well. To avoid it, retire a merged document's context (`context retire`, or `poll once --retire-completed`) before editing it again.

## Acceptance criteria

- Library test with a local remote: a document is shared, the main branch takes its content by a merge commit, its remote branch is deleted, the context is not retired, and a save adds an edit. A poll reads `Unpublished`, and `item sync` publishes the branch.
- Library test: a shared branch deleted on the remote while it held commits the main branch never had still reads `RemotelyDeleted`.
- Desktop model test: the first case offers Share and not Republish….
- No new SSH case.

## Related

- vh-hrbr4 (`01M8KFT1KMYNP29PMA1PTAV81X`): close, promote and context cleanup leave the poll's materialization record for the item. A different table, the same family of per-item remote state that outlives the item's context.
- `history_unknown` at `document promote --prepare` on a document freshly re-opened and published, seen in this repository on 2026-12-05 and 2026-12-06 and cleared by `poll once`. Possibly another face of the same record handling. Not investigated.
