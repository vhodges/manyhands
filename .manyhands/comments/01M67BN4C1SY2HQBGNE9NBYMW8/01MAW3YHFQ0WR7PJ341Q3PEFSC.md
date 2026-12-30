---
id: 01MAW3YHFQ0WR7PJ341Q3PEFSC
item_id: 01M67BN4C1SY2HQBGNE9NBYMW8
created_at: 2026-12-27T16:04:44.758139894Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done; review-ready.

**Change.** `Answer` gains `host` (the host a stop is about when its data names none). `comment::saved` (comment add), `comment::resumed` (resume of a comment's publication) and `conflict::published` (resolution's comment continuation) keep the child synchronization's authority from its data; `reply.rs` passes `data.authority().or(host)` to `outcome::offered`, so `host.approve`/`host.replace` come first with `authority` and `root`, then `request.retry`. No new ResultCode or RecoveryActionKind. `published` is shared with non-comment resolutions, so those keep the host too. `Seen` got `#[allow(clippy::large_enum_variant)]` because `Answer` grew.
**Docs amended:** cli-contract RFC, C4 design Known Limits, Wave 03.

**Tests added.**
- Unit: `bind::comment_tests::a_comment_whose_publication_stopped_for_an_untrusted_host_offers_its_approval` (answer and envelope); `bind::conflict_tests::a_continuation_stopped_for_an_untrusted_host_keeps_the_host`.
- SSH: `c4_comment_untrusted_host_offers_its_approval` (add offers host.approve with authority/root; approve; same request publishes) and `c4_comment_resume_untrusted_host_offers_its_approval` (resume likewise). The resolution site has no SSH case: it needs a conflict plus an untrusted host, so its unit test is the evidence there.
- CLI: `human_collaboration_tests::a_comment_stopped_for_an_untrusted_host_prints_the_host_action_as_a_next_line`.

**Checks (all via devenv, `MANYHANDS_REQUIRE_SANDBOX=0`).** Green: `cargo fmt --check`, `cargo check --all-features`, clippy `--all-targets --all-features -D warnings`, check-toolchain.sh, check-cli-no-gpui.sh, `--test e2e`; `--lib repository::mutation`, `--lib factory::workflow_tests`, `--lib factory::agent_tests`, `--bin manyhands-cli`, `--test cli`, `mutation_contract`, `mutation_replay`, `mutation_confirmation`; `mutation_remote` filters `c4_comment_`, `c4_resolution_`, `c4_conflict_read_`; `cli_remote` filters `c4_collaboration_`, `c4_conflicts_`.
Note: in the `--bin manyhands-cli` run `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window` failed once (a signal-timing test, unrelated to this change) and passed alone on rerun. Sandbox-dependent tests skip in the worker; this change does not touch `src/factory/`. Not run: the CI run, which comes after publication.

— implementer, Hopper
