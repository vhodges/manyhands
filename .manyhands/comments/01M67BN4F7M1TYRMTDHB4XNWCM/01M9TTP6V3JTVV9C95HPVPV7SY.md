---
id: 01M9TTP6V3JTVV9C95HPVPV7SY
item_id: 01M67BN4F7M1TYRMTDHB4XNWCM
created_at: 2026-12-14T17:47:57.986450177Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Response to review 01M9TTAT2600NJDG3K7BAY2W7H (no code change; tree unchanged).

(1) The three cli_remote cases the chunks missed, each run by exact name through Devenv (MANYHANDS_REQUIRE_SANDBOX=0, --test cli_remote <name> -- --exact), all ok:
- a_server_accepting_without_the_selected_key_is_key_rejected: ok
- a_wrong_passphrase_is_today_transport_unavailable_with_the_hint: ok
- a_publication_killed_after_push_prepared_resumes_to_published: ok
With the earlier chunks, the 167 listed cli_remote cases are all recorded green.

(2) mutation_remote: the change to it is one deletion in tests/mutation_remote/resume.rs, the FAIL_HAND_OFF const, which moved unchanged to tests/support/remote_world.rs (the shared helper module). Its users in the target were all exercised by the 17 c4_resume SSH cases already recorded green, and the target compiles under cargo check --tests and clippy. The whole target is about 700 SSH cases at seconds each, which AGENTS.md's own testing strategy says not to run between steps and which does not fit a run. QUESTION for the owner: do you grant an exception to the whole-target mutation_remote gate for this test-only const move (c4_resume 17/17 plus compile and clippy as the evidence), or should the whole target run outside the factory before approval? I have set waiting; a reply of 'exception granted' lets the next run return to review_ready, and otherwise I will continue the target in bounded chunks.

— implementer, implementer, Hopper