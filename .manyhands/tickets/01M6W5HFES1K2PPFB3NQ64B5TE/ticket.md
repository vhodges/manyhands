---
slug: vh-vsfbp
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-25T21:02:14Z
id: 01M6W5HFES1K2PPFB3NQ64B5TE
title: 'busy names what holds the reservation, and next: lines are runnable commands'
type: defect
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A `busy` result doesn't say what holds the repository's reservation, and
the `next: request.retry request_id=…` line names a verb that doesn't exist.
Together they made a stuck sync look like a GitHub outage on 2026-11-07.
Follow-on to `01M66HFV44YXNQ7ANJVA16TQ1H` (vh-hyksw), decision 9 of
`docs/plans/2026-11-07-remote-history-repair-design.md`.

## Evidence

- On 2026-11-07, the owner's `ticket close` of `01M6V8RK88W7F8AHPK6MQKBQ2C`
  (request `01M6VG6R8T4ZG50KZZRE6JWN0B`) printed `observing`, `connecting`
  and `retrying` four times, then answered `busy` with `Blockers: none` and
  `next: request.retry request_id=01M6VG6R8T4ZG50KZZRE6JWN0B`.
- The holder was an `item sync` from earlier that day (request
  `01M6V6K9Q80B7KXZT57NPMPH94`, operation `01M6V6KA0QNSNF1BYB28ANDK6R`, at
  `fetch_observed`), left accepted after a `history_unknown` refusal.
  `operation list` showed it, but nothing in the `busy` result pointed to
  it.
- `manyhands-cli request retry` answers `unrecognized subcommand 'retry'`.
  The way out was `request cancel --request-id <holder>`, then resending
  the holder's original command with its `--request-id`.

## Cause

From the source:

- `RemoteReservationOutcome::Busy` is a unit variant
  (`src/repository/remote/reservation.rs:119-124`). The holder is known
  where it is produced (`:922`, `:1174`, `:1475`, `:2073`, `:2558`, `:2578`)
  but is dropped.
- `passes_by_itself!` (`src/repository/mutation/outcome.rs:595-601`) offers
  only `request.retry` of the busy request itself (`:869`). The CLI note
  says "no public read names that request"
  (`src/bin/manyhands-cli/human_collaboration.rs:18-21`, `:104`).
- `request.retry` is a recovery action, not a verb. It means "send the same
  command again with the same `--request-id`", but the human output renders
  it as `next: request.retry request_id=…` (for example
  `human_local_sync.rs:167`), which reads like a command.

## Fix Direction

- Carry the holder's operation and request in `Busy`, reusing
  `records::operation_or_parent_holder` (as lifecycle `held()` does,
  `src/repository/mutation/bind/lifecycle.rs:390-426`). The result then
  names the holder's command and step.
- Offer a way out for a holder that won't finish on its own: cancel it,
  then resend it.
- Render `request.retry` as the original command line with its
  `--request-id`, or as plain text that says to resend it. Never as a
  pseudo-command.

## Acceptance

- Library unit test: a `busy` caused by an accepted, stuck sync names that
  sync's request and operation.
- CLI test over a `file://` remote: the human `busy` output names the
  holder, and every `next:` line is a runnable `manyhands-cli` command.
- The JSON shape is extended additively, and `docs/RFC/cli-contract.md` is
  updated.
- No SSH case: the reservation decision doesn't depend on the transport.
