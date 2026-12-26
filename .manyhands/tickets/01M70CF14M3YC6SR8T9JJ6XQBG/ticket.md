---
slug: vh-ype2f
queue: implementation
priority: 20
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-26T02:03:43Z
id: 01M70CF14M3YC6SR8T9JJ6XQBG
title: Cache session passphrases per key, so one key does not evict another
type: gap
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The session credential cache holds one passphrase at a time. With two protected keys in use, unlocking one is undone by any job that uses the other, so the first key's "needs unlocking" comes back.

Follow-up from Wave 03 D6 (ticket `01M4CC0VN3VPVVQ3RNWJKXWEVX`), owner decision 25 and Known Limit K-23. D6 records the limit and pins today's behaviour with a two-key test; this ticket removes it.

## Evidence

- `SessionCredentials` keeps a single cached passphrase. Every authenticated operation calls `reconcile_source`, which clears the cache when the cached key differs from the key the operation uses (`src/repository/keys/session.rs:304-310`; `src/repository/transport/operation.rs:108`).
- Every unlock clears the cache before asking (`session.rs:350`).
- The desktop runs every repository's polls, retirements and user jobs on one worker with one session (D6 design Facts 13 and 35). So with repositories on keys A and B: Unlock… for A succeeds, the next background poll of a B repository evicts A, and A's attention returns at its next poll; A's next Share prompts again.

## Expected

- The session caches each supplied passphrase per key, for the session's lifetime, so a job using key B does not evict key A.
- A key's entry is cleared when that key is cleared, removed, deleted or replaced, when its source or selection changes, and when an unlock with it fails.
- Nothing is persisted, and no type that holds a passphrase derives `Debug` or `Display`.
- The `blocked` slot for background refusals keeps working per key.

## Acceptance

- A library test: unlock A, run an operation with B, then an operation with A succeeds without asking the provider again.
- Tests for each clearing rule above.
- D6's two-key desktop test (decision 25) is updated from "A's attention returns" to "A stays unlocked", and K-23 is removed from D6's known limits.
