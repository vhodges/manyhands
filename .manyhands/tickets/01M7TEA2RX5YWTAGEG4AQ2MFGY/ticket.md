---
slug: vh-n8e0g
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-30T22:45:38Z
id: 01M7TEA2RX5YWTAGEG4AQ2MFGY
title: Say why when a lock, not a row, holds a writer back, and never name the wrong holder
type: gap
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
Three places still answer a plain `busy` that neither names a blocker nor says why, and one of them can name the wrong holder. They were found by the review-ready runs of vh-bhepg (concurrent writers: attribute, serialize, name the blocker; closed 2026-11-19, merged as 02dcdfb3; design `docs/plans/2026-11-18-concurrent-writers-design.md`, whose goal 4 is that every busy names the blocker).

## The owner's decision (2026-12-30)

Option A: give reasons, record no holders. The write lease and the index lock do not record who holds them. A refused writer names a blocker when an operation row shows it, and otherwise says which lock was in the way. A holder file beside the write lease (option B) was declined: a write and rename on every lease at about 80 call sites, a window where the file reads missing or old, a stale file after a crash, and a blocker schema change, for leases that a holder with no row keeps only briefly. The index lock is one file lock for the whole data directory that every read holds shared, so recording its holder is not practical in either option.

## What changed since it was filed

Rechecked on 2026-12-30 against main 56d59d7c3. All three gaps stand. 3e46836db, earlier on the day the ticket was filed, only narrowed which row is named.

## Evidence

- (1) The index lock at a request's start. `write_records` (`src/repository/mutation/records.rs:1132-1149`) takes `cache_write_guard`, an exclusive file lock on `<data dir>/manyhands.sqlite3.recovery.lock` with a fixed 250 ms wait (`src/repository/coordination.rs:216-222, 327-332`), then `BEGIN IMMEDIATE`. A timeout becomes a `ReadError` busy (`src/repository/read/mod.rs:250-263, 281-284, 303`), and acceptance answers a plain `busy` with no blocker and no wait (`src/repository/mutation/execute.rs:477-498, 534-548`, through `read_failure` and `Answer::of_read`). Re-entry does the same but keeps the request accepted (`reenter.rs:106-112`). Settlement swallows the failure and answers the domain's result marked `unsettled` (`settle.rs:141-157, 205-213`); this ticket leaves that as it is.
- (2) The write lease records no holder. A lease timeout goes through `waited`, `waited_holding` and `live_holder` (`src/repository/blocker.rs:287-313`; `src/repository/read/status.rs:1241-1305`). A holder with no row gives `LiveHolder::Nothing`, a plain `busy` at once (`blocker.rs:305-307`), for example the snapshot lease around a conflict read (`src/repository/remote/conflict_read.rs:447, 841`).
- (2, the wrong name) The second pass of `live_holder` (`status.rs:1295-1303`) names the newest local row outside `LEASELESS_STATES` (`status.rs:209-215`) whose process exists, live only because the lease is held. That pass is how ordinary writers are named (`a_second_writer_held_off_by_the_lease_waits_for_the_live_peer_and_names_it`, `tests/mutation_replay/reenter.rs:1191`). But a long-lived app's row left in a lease-holding state (for example `created` after an error) is then named as the holder of someone else's lease.
- (3) An unreadable index. `waited_holding` treats `LiveHolder::Unreadable` as worth waiting for and sleeps the whole budget, 5 s at 50 ms polls (`blocker.rs:162-169, 307-313`). `live_holder` throws the read error away (`status.rs:1244`), so a degraded index (refused at `read/mod.rs:513`) looks the same as a moment's contention. While the exclusive index lock is held, `live_holder` cannot take its own shared lock, so it always reads `Unreadable` then.
- The blocker, `BlockerDto` (`src/repository/mutation/dto.rs:1232-1250`; `schemas/v1/blocker.schema.json`), requires an `operation_id` and a family of `local`, `remote` or `key_material`, with no other properties, so a busy with no operation has nowhere to say why. The message is fixed per code (`src/results.rs:607-608`).
- Tests that pin today's answers: `src/repository/read/status_tests.rs:463` (a lease whose holder has no row, and the index's lock in the way, name nothing); `src/repository/blocker.rs:707` (unreadable throughout: the whole budget, then the answer as it is); `tests/mutation_replay.rs:1106` (a plain `Busy` from the record functions while the index lock is held). The two-writer tests are `tests/mutation_replay/reenter.rs:1191, 1263`.

## Expected

1. The index lock at a request's start (1): acceptance and re-entry go through the same wait as `begin_lifecycle` (`waited`), so a live operation, such as an `indexing` row, is waited for and named in `data.blocker`. With none, the answer gives the reason that the index lock was in the way. The index lock's wait becomes injectable, as `lease_wait` is (`src/repository.rs:575, 4687-4692`), so tests spend no real time.
2. A write lease held with no row (2): answered at once, as today, with the reason that the repository's lease was in the way.
3. The wrong name (2): keep the second pass, which names ordinary writers. Find what leaves a local row in a lease-holding state after its call has answered while its process lives on (the example above: `created` after an error), and end that at its source, so that the pass names a row only when its call is still at work. If some such rows must stay, the pass must not name them, and the review-ready comment says which and why.
4. An unreadable index (3): `live_holder` keeps the read error's code. A degraded index (`index_unavailable`) is not waited for: the writer answers at once with that reason. A moment's contention (the index lock in the way) still waits as today.
5. The reason: a `busy` with no blocker gains a reason in `data` (the repository's lease, the index lock, or the index unavailable; the names are the implementer's), as an addition within v1 to the CLI contract and its schemas. `data.blocker` keeps its shape. The CLI's human output says which lock it was. `docs/RFC/cli-contract.md` and the concurrent-writers design say that a lease or lock with no operation is answered with a reason, not a name (owner decision 2026-12-30).

## Acceptance

- A two-writer test in `tests/mutation_replay/reenter.rs`, with `hold_lease_for_testing` and the step clock: a lease held by a writer with no operation row answers `busy` at once with the lease reason, and names no row.
- A test where a live process's leftover row (from the source item 3 ends) sits beside another writer's rowless lease: the leftover is not named. `a_second_writer_held_off_by_the_lease_waits_for_the_live_peer_and_names_it` still passes.
- The index lock held at acceptance: the writer waits for a live peer and names it, and with no live peer answers with the index-lock reason, with no real 250 ms wait.
- A degraded index answers with its reason at once, with no 5 s wait.
- The tests that pin today's answers (`status_tests.rs:463`, `blocker.rs:707`, `tests/mutation_replay.rs:1106`) are changed deliberately, each with its reason; none is deleted.
- No test depends on load or wall time.

## Testing

Per `AGENTS.md`'s test regime: the local CI tier; the area rows of every path the change touches (`src/repository/mutation/`, `src/repository/read/`, `src/repository.rs`, `--lib repository::coordination` and `--lib repository::blocker` for those files, `schemas/`, and `src/bin/manyhands-cli/` if the human output changes); and, because `busy` answers gain a field, each test that names the changed output ("A changed answer").