---
slug: vh-ydygm
deps:
- 01M91AM8JV71BNVYGNJHXTCAPR
cycle: 06b
wave: '07'
id: 01M998ZXJGAAEKNPAT1NB1WRF9
title: 'Wave 07 Cycle 06b: The dispatcher: running, checking and publishing'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-09T21:48:41Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 07 Cycle 06b (docs/Waves/wave-07-implementation-queues.md), split from Cycle 06 (vh-eqzn3) on 2026-12-07, and from Cycle 06c (vh-0z35y, `01M9BTJTH2JDEB6X5H54W11P45`) on 2026-12-08 by this Cycle's decision 1. Cycle document: docs/Cycles/wave-07-cycle-06b-running-and-publishing.md (`01M9BVVSK8RQ1N5RHNAC4R2MWA`); design and plan: docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-{design,implementation}.md (`01M9BVVTMGMB0VY7R7PMWK3D4V`, `01M9BVVVP71N8A4AKQYTPXCRSQ`). Approved 2026-12-08 (decision 4); implementation authorized (decision 5). Depends on Cycle 06 (closed); Cycles 06c and 07 depend on this Cycle.

Scope:

- The test seam for publication (Cycle 06's decision 9): library tests fetch from and push to a local bare repository through the ordinary transport code.
- The factory's synchronization, which never merges, and its cancel and resend.
- The worker record written, published and removed (`MH-FIELD-004`).
- Bringing commits into a ticket's branch, and adopting new tickets' branches.
- The store's runs: steps, ends, outcomes and owed writes.
- The exchange: the pack in, the defensive read of the pack and ref list out, quarantine refs, and the bounds on the files and the object count (the pack's inflated size and delta depth are Cycle 07's, decision 3).
- The worker host and harness interfaces, a test host and a fake harness, and the worker's side.
- Runs in the tick: before a run, after it (the guard, recording, bringing in, publishing, flags, parks, letting go), the effect of every answer, and restart.
- Notices to the operator and the new events; the amendments to the RFC, the PRD, the Git workflow RFC and the CLI contract.

Not in this Cycle: the `close` and `notify` actions, notices to people, the rails, `factory stop --now`, `factory clear`, `factory status --watch` and `--id`, `factory run --once` and `--until-idle`, the findings carried from Cycle 06 and the SSH case are Cycle 06c's; the sandbox, the network and the real harnesses are Cycle 07's.

Acceptance: the library end-to-end test through the test seam with a fake harness, in which a run publishes, a guard refusal flags, and a conflict parks while another ticket of the same repository carries on; restart at every step; AGENTS.md's local gate, with every SSH-harness target once.