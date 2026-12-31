---
id: 01MB4NNMTMD77A3SF78R49DPFZ
item_id: 01M6K0600RYRT2KXG632QY1P39
created_at: 2026-12-30T23:48:23.294258681Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready again. Both findings of 01MB4DQMBHPV54AHPNXJM9F32V are addressed (commit "fix: a fetch captures its tracking tips before its connection; a publication's refresh writes only a tip that holds the push").

1. Older advertisement after an advance (src/repository/transport/remote.rs, operation.rs): a connection now reads the remote's tracking refs (`TrackingBaseline`) before `connect_auth`, so before its advertisement can be stale, and the fetch's old tips come from that baseline instead of being read at the transfer. An advance between the advertisement and the old-tip capture is now seen as a local advance past the old tip: the fetch skips that tip (no failure, nothing older written). The baseline follows the connection's own writes. Row: `a_local_advance_after_a_fetchs_advertisement_is_not_written_back` (advance at the connection's first transfer; fails with the baseline removed).

2. Publication refresh authority (sync.rs, remote.rs): `track_from_fetch` passes the verified pushed OID to a new `fetch_exact_publication`, which writes a tracking tip only when it holds the pushed commit (equal or descendant) and is forward of what tracking holds (or tracking is absent). Otherwise tracking stays, nothing fails; ordinary poll/fetch behaviour is unchanged (the floor is set for that one transfer). Row: `a_publication_refresh_writes_only_a_tip_that_holds_the_push`: split endpoints where Fetch moves to a side tip (stays), shared endpoint where the peer force-moves Fetch beside the push (stays), shared endpoint where the peer builds on the push (moves to the descendant); the primary's published marker is written in each. It fails with the floor removed. Context rows for the same refusal are not added: a context's remote branch exists only through its own push, so there is no side tip to serve; the existing context rows cover serving/not serving. Design doc decision 29 amended to say so.

Checks (MANYHANDS_REQUIRE_SANDBOX=0, all green on this tree): cargo fmt --check, cargo check --all-features --locked, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh; e2e 5 passed; `--lib repository::remote::` 552 passed; `--lib repository::transport` 54 passed; targets ssh_transport, ssh_fixture, remote_observation, remote_polling, remote_synchronization, remote_merge_recovery, remote_reservation (13) all exit 0; mutation_remote c5_lifecycle_tracking_ (the four decision 29 guard rows), c5_lifecycle_cache_loss_, c5_poll_, c4_merging_ exit 0; cli_remote c5_polling_ exit 0. Not rerun this round (unchanged by this delta, recorded green in the previous review-ready comment): closure, promotion, ticket_closure, document_promotion, comment_publication, mutation_bridges and the other mutation_remote/cli_remote filters. The real-sandbox tests skip in the worker. No branch CI run is visible from here.

Next: reviewer.

— implementer, Hamilton