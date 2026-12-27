---
slug: vh-ryq8w
deps:
- 01MAQ890A7ZFTC6DTD80T9N9CJ
id: 01MAW2P0EMKMSWWWFTR006R632
title: 'Factory: keep an imported OpenCode login from going stale (read its expiry, refresh it on the host)'
type: gap
status: open
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
OpenCode's login in the factory is an imported one (`Login::Imported`, `src/factory/config.rs`): `factory login` keeps the file `opencode auth export` writes, and each run's `prepare` imports it into a fresh home (`src/factory/home.rs`, `run_import`). A refresh that a run makes is lost with that home, by design (the Wave 07 Cycle 07b design, Alternatives Rejected: a login written back after a run would trust a worker's file). Claude Code's token and Codex's linked login do not have this problem.

On 2026-12-25 the kept login, exported 2026-12-13 14:57 UTC, stopped working after about 12 days, and the reviewer's runs failed with `provider.auth` 401 (vh-ra8h5, `01MAQ890A7ZFTC6DTD80T9N9CJ`). The likely mechanism, unverified: the kept access token expires; the first run after that refreshes it and uses up the kept refresh token; every later run is refused. Expect it about 12 days after each sign-in. The last sign-in was 2026-12-25 18:40 UTC, so about 2027-01-06.

vh-ra8h5 (owner decision, 2026-12-27: its options 1 and 2) makes such a refusal pause the harness's agents with one notice, instead of marking tickets stuck. This ticket is its option 3: it removes the cause, for OpenCode.

Wanted, in two parts; the second needs the first:

1. Read the expiry: the host reads the access token's expiry from the kept export and, once it is nearer than a run can last (`run_timeout_minutes`), pauses the harness's agents with a warning before any run fails, through vh-ra8h5's pause.
2. Refresh on the host: before that point, the host has OpenCode refresh the login in a login sandbox, never a worker's, and exports it again, so that no worker's run ever refreshes it and the kept login stays usable without a new sign-in.

First step, the owner's, at their terminal: look at what `opencode auth export` holds for the signed-in provider (its fields, whether it has an expiry, and whether OpenCode can refresh a login without a model call). The kept login is a credential: no agent reads it. Then lay out the design for the owner before planning. The export's format is OpenCode's own and can change, so the design says what happens when it cannot be read: vh-ra8h5's pause on a refusal still applies.

Security: the refresh runs a harness on the host with the login and the network, so it needs a security review, as Wave 07 Cycle 05 had, and keeps Cycle 07b's rule that a worker's file is never trusted: only a refresh the host runs writes the kept login.

Tests: library unit tests with an injected clock and a stand-in export (expiry far off, near, past, and unreadable). No real login, no network, no new SSH case. It changes `src/factory/`, so the real-sandbox tests run outside the factory before its approval.

Filed 2026-12-27 on the owner's decision, as option 3 of vh-ra8h5.