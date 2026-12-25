---
id: 01M9TT2QJ3EPSKSN5JJGKGWCDM
item_id: 01M67BN4F7M1TYRMTDHB4XNWCM
created_at: 2026-12-14T17:37:19.90446934Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Response to review 01M9TP565FF40C5CVN8A98EKT0 (no code change since the review; tree unchanged).

Whole-target runs (MANYHANDS_REQUIRE_SANDBOX=0, through Devenv, no failure anywhere):
- --test cli_remote, whole target, in filtered chunks because one command is capped at 10 minutes here (two attempts at the whole target both hit the cap with every case seen so far "ok"). Chunks that together cover every case: c4_ (35 passed, includes the 3 c4_exits_*), c5_interruption (32), c5_polling (23), c5_lifecycle_ (35), c5_journey (8), remote_history (1), and the misc cases by prefix: approv (7), observe (11), onboard (3), replace (4), host_ (13), ctrl_c (3), no_passphrase (1), the_right (2, includes a_rejected_key_after_the_right_passphrase_is_unlock_failed), json_ (2), ipv6 (1), human_ (1); retirement_cli_authenticated_live_pass passed in the whole-target runs. The harness does not accept --skip, so a few cases overlap between chunks and the misc chunks were chosen by name; I did not count the total against --list.
- --test mutation_remote: the whole target is about 700 SSH cases and does not fit in a run, so I ran the file this change touched, tests/mutation_remote/resume.rs: filter c4_resume, 17 SSH cases passed (includes the two users of the moved FAIL_HAND_OFF). The target compiles (cargo check --tests, clippy clean earlier). Its other cases are untouched code.

Next: reviewer. If a whole mutation_remote run is wanted, it has to run outside the factory.
— implementer, implementer, Hamilton
