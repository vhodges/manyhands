---
id: 01M9FWZ7B01EPPRVJT2N4WWWPQ
item_id: 01M9BTJTH2JDEB6X5H54W11P45
created_at: 2026-12-10T11:56:14.466138307Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Tasks 5 to 8, 2026-12-10.

Task 5 (28856d26..2bd751b2): notices to people. A ticket's person (assignee, else the queue's owner, else the operator) resolved when a notice is told; told once per recipient and reason; one order across owed and state-derived notices with a 60 s budget measured by the commands' waits; checks between notices for a stop (keeping its kind), a lost lock and a new Ctrl-C. Seven new tests red then green; the six Cycle 06b notice-count controls unchanged and green. Rulings 5-1, 5-2. Review approved.

Task 6 (8889a300..967225f3): actions after a run, the notify action and letting go whatever the take. Table actions_after_a_run red then green. Rulings 6-1, 6-2. Review approved.

Task 7 (919ef3d2..c0811878): the close action, test first with a design checkpoint (1 Blocking, 6 Important, ruled 7-1 to 7-10). K-13 judged by state, then whether the close left its operation unfinished, then the code; the paid mark, result, step and notices in one transaction. Table the_close_action (29 rows, 146 s) red then green. Review approved; rulings 7-11 to 7-15, one small fix for the final fix wave.

Task 8 (8eabbb22..36754d2c): the rails and stop --now (timeout, stuck, backoff after a rate limit and after host start failures, ending runs). Table the_rails (23 rows) and unit tests red then green; eight existing hosted tables green. Two existing Cycle 06b rows changed by the start-failure backoff; the owner approved their edits (E-17, E-18) on 2026-12-10. Review approved.

Only targeted tests by exact name and the static gates have run; the fast and SSH tiers run once at Task 17. About 45 Minor findings are deferred to the final review, some marked for its fix wave. Next: Task 9, the factory clear command and its request.