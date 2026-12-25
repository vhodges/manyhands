---
id: 01M9TP0JFBA92SP4EK13RXK3TR
item_id: 01M67BN4F7M1TYRMTDHB4XNWCM
created_at: 2026-12-14T16:26:14.83003442Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. The SSH harness DOES start inside this factory worker: the three moved cases ran and passed here, so no outside run is needed for them.

Change (tests only, no src/): the three cases now live in tests/cli_remote/exits.rs as c4_exits_transport_refusals, c4_exits_index_hand_off_refused, c4_exits_poll_holds_the_reservation, chained into tests/cli_remote.rs. Shared instead of copied: R1-R6/C1/C2 are pub(super) in collaboration.rs (interruption.rs's copies gone); approve() is unlock.rs's (interruption's copy gone); FAIL_HAND_OFF moved to tests/support/remote_world.rs, shared by cli_remote and mutation_remote/resume.rs. ROWS in tests/cli/collaboration_exits.rs and the comment in lifecycle.rs use the new names; interruption.rs's module doc dropped the exit-evidence bullet. Windows dead_code: C2 and approve imports in interruption.rs are #[cfg(unix)] (only unix code uses them); I checked every other import by hand for non-unix use but could not build for Windows here.

Checks (MANYHANDS_REQUIRE_SANDBOX=0 where tests ran):
- cargo check --all-features --locked --tests, cargo fmt --check, cargo clippy --all-targets --all-features --locked -D warnings: clean.
- --test cli collaboration_exits: 20 passed.
- --test cli_remote, by exact name: the three c4_exits_* cases, plus c4_interruption_lost_stdout: each 1 SSH case passed.
- --test mutation_remote, by exact name: c4_resume_comment_hand_off, c4_resume_republish_hand_off (the users of the moved FAIL_HAND_OFF): passed.
Not run: the whole cli_remote/mutation_remote targets (AGENTS.md: never between steps; cli_remote's other cases are untouched code apart from imports) and the fast tier.
Follow-up proposal: tests/mutation_remote.rs, merging.rs and remote_synchronization.rs still inline the same trigger SQL; they could use FAIL_HAND_OFF too.
— implementer, implementer, Hamilton