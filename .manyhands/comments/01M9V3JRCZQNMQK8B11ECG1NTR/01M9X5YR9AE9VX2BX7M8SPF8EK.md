---
id: 01M9X5YR9AE9VX2BX7M8SPF8EK
item_id: 01M9V3JRCZQNMQK8B11ECG1NTR
created_at: 2026-12-15T15:43:21.46364907Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. `comment add` on a ticket now answers `ticket_closed` before anything is committed when the publication remote's primary shows the ticket closed (owner answers 1-4 of comment 01M9WYWTQ3DHS0D0Y25N48S02T followed: fetch failure skips, `comment add` only, ref-only fetch, skipped with no remote).

What changed:
- src/repository/remote/sync.rs: `remote_primary_closes_ticket` fetches only the primary ref (exact fetch, scoped action fence, no reservation, no local branch change) and reads the ticket's closure at the fetched tracking ref. `prepare::primary_holds_closure` is its reader.
- src/repository/mutation/progress.rs: `Session::remote_closes_ticket` (default false; the call session answers with its credentials, false on any failure).
- src/repository/mutation/bind/comment.rs: a new (non-restart) ticket request calls it before `submit_comment_with_metadata` and refuses `TicketClosed`. Found by `mutation_remote c4_comment_unfinished_local_sync`: a write that local work already refuses (`local_work_refuses_write` in src/repository.rs) skips the fetch, so refused requests still open no connection.
- tests: new library test `repository::remote_closure_comment_tests` (RemoteWorld local remote; closed on remote main -> `ticket_closed`, branch tip unchanged; open on remote main -> saved). `tests/cli_remote/interruption.rs` `c4_interruption_comment_add_then_item_sync` now releases the check's first held advertisement and presses on the synchronization's, since comment add's first connection is now the check.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: clean on the final tree. Tests: `--lib repository::remote_closure_comment_tests` ok; `--lib repository::comment_publication_tests` 46 ok. SSH targets, final code except as noted: remote_synchronization 70, remote_merge_recovery 29, remote_polling 88, remote_observation 15, ssh_transport 124, comment_publication 41, cli_remote 167, all passed. mutation_remote: full target run before the last fix, 810 passed and one failure (`c4_comment_unfinished_local_sync`, fixed above); after the fix `--test mutation_remote c4_comment_` 35 passed. No sandbox tests were in scope. The fast tier was not run (not the implementer's).

Not done / follow-ups for a person: `ticket save` is not checked, as decided. The check fetches into the primary's tracking ref without a reservation, so a concurrent `item sync` could see it move; both write the same fetched value.

— implementer, implementer, Hopper