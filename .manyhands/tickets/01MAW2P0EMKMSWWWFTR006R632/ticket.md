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

On 2026-12-25 the kept login, exported 2026-12-13 14:57 UTC, stopped working after about 12 days, and the reviewer's runs failed with `provider.auth` 401 (vh-ra8h5, `01MAQ890A7ZFTC6DTD80T9N9CJ`). The likely mechanism, unverified: the kept access token expires; from then on each run refreshes it from the kept refresh token, whose new tokens are lost with the run's home; and some time later the provider stops accepting the kept refresh token, so every run is refused. The kept access token lasts 10 days (below), and last time the refusals began about two days after it would have expired. The current one expires 2027-01-04 18:40 UTC.

vh-ra8h5 (owner decision, 2026-12-27: its options 1 and 2) makes such a refusal pause the harness's agents with one notice, instead of marking tickets stuck. This ticket is its option 3: it removes the cause, for OpenCode.

Wanted, in two parts; the second needs the first:

1. Read the expiry: the host reads the access token's expiry from the kept export and, once it is nearer than a run can last (`run_timeout_minutes`), pauses the harness's agents with a warning before any run fails, through vh-ra8h5's pause.
2. Refresh on the host: before that point, the host has OpenCode refresh the login in a login sandbox, never a worker's, and exports it again, so that no worker's run ever refreshes it and the kept login stays usable without a new sign-in.

What the kept login holds (the owner looked on 2026-12-27, as `deckhand`, with a script that printed field names and lengths and no secret): `logins/opencode/auth.json` in the factory directory is OpenCode 2's export, a list with one record: `id`, `integrationID`, `label`, `active` (true) and `value`, which holds `type` (`oauth`), `methodID`, `refresh`, `access`, `expires` and `metadata.accountID`. `expires` is in epoch milliseconds: 1799088048207, 2027-01-04T18:40:48Z, exactly 10 days after the sign-in at 2026-12-25 18:40:48 UTC. So the access token lasts 10 days, and the host can read its expiry without reading a token. The 2026-12-13 export's expiry was not read: if it also lasted 10 days, it expired 2026-12-23 14:57 UTC, and the runs went on working for about two days after that, until the refusals began on 2026-12-25 at 13:43, which would mean the kept refresh token is not refused on its first reuse. Running `opencode auth export` as `deckhand` in an ordinary shell answers `[]`: `factory login` signs in in a throwaway home and keeps only the export, so deckhand's own OpenCode store is empty, and that answer says nothing about the kept login.

Still open for the design: OpenCode 2.2.1's `auth` verbs are `list`, `login`, `logout`, `export`, `import` and `switch`, with no refresh, so a host refresh (part 2) needs a run of OpenCode that makes a request, or another way the design finds. The design says which, what it costs, and what happens when the export cannot be read (vh-ra8h5's pause on a refusal still applies), and is laid out for the owner before planning. The kept login is a credential: no agent reads it.

Security: the refresh runs a harness on the host with the login and the network, so it needs a security review, as Wave 07 Cycle 05 had, and keeps Cycle 07b's rule that a worker's file is never trusted: only a refresh the host runs writes the kept login.

Tests: library unit tests with an injected clock and a stand-in export (expiry far off, near, past, and unreadable). No real login, no network, no new SSH case. It changes `src/factory/`, so the real-sandbox tests run outside the factory before its approval.

Filed 2026-12-27 on the owner's decision, as option 3 of vh-ra8h5.