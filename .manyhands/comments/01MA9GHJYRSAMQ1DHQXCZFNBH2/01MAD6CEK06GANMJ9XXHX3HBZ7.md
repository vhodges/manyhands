---
id: 01MAD6CEK06GANMJ9XXHX3HBZ7
item_id: 01MA9GHJYRSAMQ1DHQXCZFNBH2
created_at: 2026-12-21T20:59:21.350523324Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Wave 08 Cycle 06 (vh-smwk9) is review-ready (2026-12-21) with this ticket's work: the five tests' waits are hang bounds, not speed bounds (the SSH watchdog 300 s, the CLI's per-call limit 120 s, the promotion waits 120 and 300 s, the helper-audit wait 60 s), `exits::launch` reports each step, the SSH harness prints a failed case's panic location and (in privacy targets) its message, and the Windows-only retry entry is gone. All five passed on their first attempt on Windows in the whole Build run 50851769652. One open point for the owner: `quality2_f11_does_not_adopt_reclaimed_owner` failed once alone on Windows in Build 50799273445 (its first refresh never reached its persist hook within 120 s, so not a speed bound) and has passed every time since (50811305559, 50851769652); its cause is not found, and the observations of each refresh's result stay in the test. It closes with the Cycle (decision 13).