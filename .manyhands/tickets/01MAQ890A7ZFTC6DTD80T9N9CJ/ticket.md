---
slug: vh-ra8h5
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-28T15:38:46Z
id: 01MAQ890A7ZFTC6DTD80T9N9CJ
title: 'Factory: a login its provider refuses marks each of its agent''s tickets stuck in turn'
type: gap
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
Found 2026-12-25 on this project's factory (`deckhand` on defiant). From 13:43 to 17:53 UTC every reviewer run (worker Dijkstra, OpenCode, `openai/gpt-6.1-sol`) failed right after "Imported 1 credential" with `{"type":"error",…,"error":{"type":"provider.auth","message":"Request failed: 401"}}`, most within about 30 seconds: 24 runs, between 162 and 196. The last good reviewer run, 160, ended at 13:30 UTC. Each failed run counted as `no_change`, so each ticket at `review_ready` was marked stuck (`no_commits`) after its second, and the reviewer then idled with `nothing_matches`. When it was noticed, twelve tickets were stuck: vh-ftvn7, vh-9gry9, vh-v4map, vh-q1dac, vh-rv7wd, vh-a22w3, vh-30s0x, vh-3m4xe, vh-a7mda, vh-tcnyx, vh-s3hqv and vh-tpds8. The owner signed OpenCode in again at 18:40 UTC, and their stuck marks were cleared with `factory clear` (clear requests 6 to 17).

This is Wave 07 Cycle 07b's decision 16, "A refused login is a Known Limit": runs on a kept login that its provider refuses fail after they start and count, and the operator signs in again and clears the stuck marks. In use it costs more than the decision expected. The dispatcher went on taking each ready ticket of the agent and spent two runs on each. The operator was sent 24 stuck notices (two for each ticket, to the operator and to the queue's owner), each naming a ticket and `no_commits`, none naming the login. `factory status` showed the stuck tickets and nothing about the reviewer's login, so from outside the stall did not read as a sign-in problem.

Why the login stopped working: OpenCode's login is an imported one (`Login::Imported`). `factory login` keeps the file `opencode auth export` writes, and each run's `prepare` imports it into a fresh home (`src/factory/home.rs`, `run_import`). What a run refreshes is lost with that home, by design (the Cycle 07b design, Alternatives Rejected: "A copy of each login per run, written back after it: a refresh is lost or a worker's file is trusted"). The kept export was from 2026-12-13 14:57 UTC, so it lasted about 12 days. Probably its access token expired and its refresh token had already been used by an earlier run, the case decision 16 names as "an OpenCode export whose token was used". Unverified: the tokens' lifetimes, since the kept login was not read. Expect it to happen again about 12 days after each sign-in.

What could change, to choose with the owner before any design:

1. Recognise a refused login by the harness's error event, as the rate-limit rule does (`RateLimit`, `rate_limit_patterns`, Cycle 07b's K-6): OpenCode's `provider.auth` or a 401, and the matching Claude Code and Codex messages, as a default per built-in harness with a key in `[harness.<name>]` for a custom one.
2. On a refused login, pause the agents of that harness (a new pause reason, such as `login_refused`) instead of counting the run: no stuck mark, one notice to the operator that names the harness and `factory login`, the pause shown by `factory status`, and lifted by the next `factory login` of that harness.
3. Keep an imported login usable from the host, outside any worker's sandbox: a refresh and a fresh export before a run, or a look at the export's expiry that pauses the agent before its runs fail.

Decision 15's caution applies to option 1: a worker can forge its harness's error event. A forged refusal would only pause its own agent and tell the operator, which seems acceptable, but the design should say so.

Owner decision, 2026-12-27: options 1 and 2. A refused login is recognised by the harness's error event, and instead of counting the run it pauses the agents of that harness (`login_refused`), with one notice to the operator that names the harness and `factory login`, the pause shown by `factory status`, and lifted by the next `factory login` of that harness. Option 3 is its own ticket, vh-ryq8w (`01MAW2P0EMKMSWWWFTR006R632`), which depends on this one. To settle in the design: whether the pause covers every agent of the harness (for Claude Code, both the implementer and the closer) or only the agent whose run was refused; how the operator lifts a pause that a provider's outage caused, besides signing in again; and decision 15's caution, since a pause per harness lets one forged refusal pause every agent of that harness until the operator signs in.

Seen the same day, and separable: `factory status` run outside the dispatcher's environment (over SSH as `deckhand`, with no `claude` on `PATH`) showed the implementer and closer as `paused` with `harness_unavailable` while the dispatcher was running them, because the CLI judges the runnable harnesses by its caller's `PATH` (`runnable_set` in `src/bin/manyhands-cli/dispatcher.rs`). That is filed as vh-zjzva (`01MAW2NX66286JVG7SYFP0C3XT`). And at about 18:17 UTC a network outage (`EAI_AGAIN`) ended two implementer runs, 191 and 194, after Claude Code's own retries; they counted too, a transient failure of the same kind as a refused login.