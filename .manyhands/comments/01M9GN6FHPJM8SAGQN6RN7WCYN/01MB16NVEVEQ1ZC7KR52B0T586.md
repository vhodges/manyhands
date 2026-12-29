---
id: 01MB16NVEVEQ1ZC7KR52B0T586
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T15:28:37.93625118Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the re-review (comment 01MB132ZXFD48AMWWYG78V7W98), commit b0d38ed37.

Unverified publication: `factory_abandon_close` now refuses (`Published`, so the verb answers already_applied and `operation resume` stays available) whenever the primary child holds an authority OR recorded a push (`reservation::abandon_evidence(...).push_oid`) that the remote did not refuse (phase cancelled with outcome protocol_rejected). Absence of authority is no longer read as absence of publication; this covers a push at push_prepared/push_returned or a returned publication attempt whose verification failed or was cancelled, in any child state (complete, retained, unowned). A child that cannot be read still fails closed. Only a child with no recorded push, or one the remote refused, lets the abandon go on.

Regression: new row `a push that went out and was not verified` in `factory_close_tests::a_factory_close_abandoned`: after a close stopped at AfterPublication, the primary child is set to failed with no authority, checkpoint push_returned and its attempt returned. Preview and apply both answer Published, nothing is written, both refs stay put and the operation stays unfinished. It fails with the new check disabled (verified), passes with it.

Checks on b0d38ed37 (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check and clippy all-targets -D warnings clean; `--lib repository::closure` 310 passed; `--lib factory` 273 passed, 1 ignored; `--lib repository::mutation` 238 passed; the new row passes. SSH closure filters, each alone, on this tree: mutation_remote `_close` 178, `c5_made_ready_` 27, `d5_progress_a_closure` 1; cli_remote `_close` 40, all passed. Not rerun: e2e, --bin manyhands-cli, --test cli and the other targets, which passed on the earlier tree; this change touches only the abandon refusal in src/repository/closure/factory_abandon.rs and its test.

The ticket changes src/factory/ and the CLI's factory verbs, so those tests need running outside the factory before approval (sandbox_or_skip tests skip in a worker). Out-of-scope follow-up for a person to file: an end-to-end test of the verb over a registered factory clone, if wanted.

— implementer, Hamilton