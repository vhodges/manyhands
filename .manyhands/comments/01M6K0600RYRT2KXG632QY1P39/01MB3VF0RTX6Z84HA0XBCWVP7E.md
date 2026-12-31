---
id: 01MB3VF0RTX6Z84HA0XBCWVP7E
item_id: 01M6K0600RYRT2KXG632QY1P39
created_at: 2026-12-30T16:10:23.044535714Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Plan, as steps:

1. Transport (src/repository/transport/remote.rs): an exact fetch's tracking write no longer fails when a local advance (decision 29 or the primary's first record) moved the ref past the fetch's captured old tip and at or past the tip the fetch would write; it skips that ref. Any other change still fails the fetch. This is what makes an advance safe beside a fetch, and says what an older advertisement may write: nothing behind the current tip. Proof: a library row using the TrackingDownloaded and BeforeTrackingWrite checkpoints.

2. Sync (src/repository/remote/sync.rs): after the verified push, where decision 29's local move leaves tracking behind (split endpoints, or a context whose tracking ref does not exist), run a best-effort fetch_exact of the pushed ref from the Fetch endpoint, which writes tracking by its own compare-and-swap. Its failure (including a held lease) fails nothing. The shared-endpoint move of an existing ref and the primary's local first record and published marker stay as they are (a held lease still fails a primary recovery_required, finished by the same request). finish_synchronization_publication gets the session for this.

3. Docs: amend docs/RFC/cli-contract.md known limit and follow-up candidate 5, and the C5 design's decision 29.

Acceptance and proving tests (library, local seam; the four decision 29 guard rows and cache-loss rows run by name on SSH):
- split endpoints, Fetch serves / does not serve the push, primary and context (marker written): sync_tests.rs rows.
- first fetch: a context's first item sync makes its tracking ref, close prepare ok with no poll; update c5_lifecycle_tracking_item_sync, c5_lifecycle_tracking_published_untracked_context_is_unknown, c5_polling_a_published_untracked_context_names_the_poll.
- lease: advance_tracking with an injected wait: context ok and tracking unchanged; primary recovery_required, then ok for the same request.
- concurrent fetch: checkpoint row, the fetch does not fail.
- promote-then-close with split endpoints through RemoteWorld with a second redirect for the pushurl.

Base: 486a653d5.

— implementer, Hamilton