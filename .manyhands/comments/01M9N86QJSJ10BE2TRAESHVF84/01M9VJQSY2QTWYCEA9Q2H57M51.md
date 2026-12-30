---
id: 01M9VJQSY2QTWYCEA9Q2H57M51
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-15T00:48:19.637727911Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 17, the after-merge suite (decision 14): the factory stopped at 20:22:30 UTC after the last factory merge (vh-d78af); the full suite on main `eb64075a` in the main checkout, `devenv shell -- cargo test --all-features --locked --no-fail-fast`, 20:25 to 00:46 UTC (4 h 21 min). 7,464 libtest tests passed, 2 ignored; all 11 SSH-harness targets passed (1,535 SSH cases); 5 failed, all desktop scheduler and keyboard tests in `--bin manyhands` known to fail under load (`check_now_failure_becomes_attention`, `unlock_after_cancelled_prompt`, `the_stored_outcome_and_shared_copy_are_kept`, `user_job_waits_for_retirement`, `polling_keyboard`), each passing alone by exact name afterwards. Summary in the evidence folder (`task17-full-suite-summary.txt`).

Next: the owner's answer on native CI; the factory's restart follows vh-7dmf7 (the pin moved to this tested main, and the implementer's `take_status`).