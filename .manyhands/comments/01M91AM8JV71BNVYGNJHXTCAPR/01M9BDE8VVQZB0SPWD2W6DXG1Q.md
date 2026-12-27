---
id: 01M9BDE8VVQZB0SPWD2W6DXG1Q
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-08T18:08:09.220232938Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-08, at `a1628834` on this branch (code unchanged since `6d145db4`). Ledger: `docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-execution.md`.

Final review (Opus, whole branch from `42fd4ff0`, with a security lens): 0 Critical, 1 Important, 9 Minor; the security lens found no hole. The Important: a setup killed in the middle of its baseline poll left that repository answering `busy` at every later setup, with no way out through the factory's verbs. Fixed as ruling 12-2: setup records its poll's request ID and sends a recorded one again first, as decision 16 has the dispatcher do.

One fix wave (`443268e1..6d145db4`): setup's poll recovers itself (F-1); setup stops asking at the first Ctrl-C (F-2); `factory run` checks its directory with setup's own checks, so no OS text reaches a reason (F-3); a malformed configuration's reason is one line (F-4); two RFC sentences (F-5). F-1, F-2 and F-4 each have a test that failed on the old code; F-3's was shown by mutation. The scoped re-review found everything addressed and three new Minor, parked by ruling 12-4. The fix wave edited no test that existed on main.

Gates on `6d145db4`. Static gates clean. Fast tier (with `--no-fail-fast`, about 2 h): 7,052 passed and 4 failed, the four known desktop scheduler flakes, each of which passed when run again alone. SSH tier, each once: `remote_polling` 87 SSH cases passed (the new factory case among them), `mutation_remote` 811 and `cli_remote` 167. `git merge-tree --write-tree HEAD origin/main` is clean; main has not moved from `42fd4ff0`.

Documents at revision 5 (not independently reviewed): the Cycle document records decisions 16 to 18, the contract text the execution changed (K-1's store at `<factory>/store.sqlite3`, K-5's Ctrl-C, K-6's baseline poll, K-10's start and resend), the acceptance evidence, four Known Limits carried to Cycle 06b and the execution's Review Record rows; the design records its Amendments In Execution.

Carried to Cycle 06b (vh-ydygm): seven Minor findings (rulings 12-3 and 12-4), in a note on its ticket at closure. Waiting for the owner's review. After approval: status `done`, `ticket close` with its preview, then the promotes of the Cycle document, design, plan and the Wave 07 document.