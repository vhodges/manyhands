---
id: 01M9RN7NWNWX3N23VPQKNE4SYV
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-13T21:34:13.65363836Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint, Tasks 4 to 8 so far: the factory runs as deckhand on defiant (dispatcher started 14:59:52 UTC) with Hopper (implementer, Claude Code), Dijkstra (reviewer, OpenCode) and Lovelace (closer, Claude Code).

Run 1: Hopper published vh-yh1jn's fix in 8 minutes (sonnet ran as claude-sonnet-5-5). Runs 2 and 3: Dijkstra failed with provider.no-route for openai/gpt-6.2-sol (F-2: an imported OpenCode login routes only the models built into the binary), and vh-yh1jn was marked stuck at run 3 (no_commits), with one notice to the person and one to the operator: journey 7's stuck half.

The reviewer moved to openai/gpt-6.1-sol in vh-tmwwt (decisions 25 and 26; the gap is vh-psr14). Its merge paused the reviewer at the factory's next poll, agent_waiting, with a notice to the operator only, while Hopper went on with vh-bctbr (run 4, 55 minutes, review_ready): journey 5. The owner approved the new digest (300dcb4d, checked against b3sum of the file on main); with the owner's OK I cleared vh-yh1jn's stuck mark (run 5, a clear run, request 1), and the clear and the unpause came in the same tick at 21:30 UTC. Dijkstra's run 6 is reviewing vh-yh1jn on the new model.

New findings: F-3, the implementer started the whole fast tier and Claude Code killed its --lib run at its 30-minute background limit; F-4, factory::config_tests::harnesses_and_sandbox_paths fails inside a worker, to be checked on main outside the factory when no worker is compiling.

Tests at this checkpoint: none run in this session since vh-dwg5b's and vh-tmwwt's gates, which are recorded on those tickets; what the workers ran is in the ledger. Ledger and evidence: docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md and its evidence folder, at 1806773c.