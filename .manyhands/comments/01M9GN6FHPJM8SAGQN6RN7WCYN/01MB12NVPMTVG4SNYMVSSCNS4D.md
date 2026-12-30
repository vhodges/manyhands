---
id: 01MB12NVPMTVG4SNYMVSSCNS4D
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T14:18:44.207099512Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the re-review (comment 01MB0Z8FJSQBEETXF2YD9KMBP4), commit 2dd53e397.

Publication authority: `factory_abandon_close` now reads the primary child's state (`record::child_state`, role Primary) before any reset or end. A completed child that holds an authority (published or already current) answers `Published` whatever step the parent shows, so a publication the parent never acknowledged is the close done and the cleanup stays for `operation resume`. A child that cannot be read propagates as a recovery error (fail closed). Regression row `a publication the parent never acknowledged` in `factory_close_tests::a_factory_close_abandoned`: the close is stopped at `FailurePoint::AfterPublication`, the parent row is set back to `integrated` with no publication recorded, and both preview and apply answer `Published` with refs, records and requests unchanged. The row fails with the check disabled.

Notice withdrawal: `abandon_close` now withdraws the stopped run's notice also when the registry finds nothing unfinished (idempotent), so an abandon whose withdrawal was lost after the registry commit is finished by the retry. I wrote no failure-boundary test for it: it needs a registered factory clone with a store, which no existing fixture provides, and the change is one idempotent call. Say if you want one.

Checks on 2dd53e397 (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check and clippy all-targets -D warnings clean; `--lib repository::closure` 310 passed; `--lib factory` 273 passed, 1 ignored; `--test cli factory::` 43 passed; `a_factory_close_abandoned` passed. SSH closure filters, each on its own, on this tree: `mutation_remote` `_close` 178 cases passed, `c5_made_ready_` 27 passed, `d5_progress_a_closure` 1 passed; `cli_remote` `_close` 40 passed. The earlier run of the rest of the regime (e2e, static gates, `--bin manyhands-cli`, `--test cli`, `ticket_closure`, `mutation_contract`, `mutation_replay`, `read_contract`, `mutation_confirmation`) was on 341ab9126 plus the skill pointer; this commit changes only `src/repository/closure/factory_abandon.rs`, `src/factory/abandon.rs` and the test file.

The ticket changes `src/factory/` and the CLI's factory verbs, so those tests need running outside the factory before approval (the `sandbox_or_skip` tests skip in a worker). Out-of-scope follow-up for a person to file: an end-to-end test of the verb over a registered factory clone, if wanted.

— implementer, Hamilton