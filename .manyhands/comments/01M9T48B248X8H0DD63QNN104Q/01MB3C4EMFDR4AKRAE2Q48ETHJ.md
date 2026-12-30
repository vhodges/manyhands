---
id: 01MB3C4EMFDR4AKRAE2Q48ETHJ
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-30T11:42:27.902954147Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Built the owner's answer "1b, 2a" (comment 01MB3A00YXA8M233CKTP3K1X4T). Commit d7e688b9c.

1b: every `[[repository]]` without a `path` now gets the directory the factory was started from (`default_clone_to`), so adding a second repository no longer moves the first. `refuse_shared_clones` runs in `read_factory_config` and refuses a file in which two repositories end up with the same clone as `invalid_sandbox_path` at the later one's `repository[<n>].path`; a second repository then needs a `path`. The template and the `manyhands-factory` skill (`skills/` and the installed copy, refreshed with `skills install`) say so.

2a: the startup warning stays human-form only, as built; `--json` keeps stderr empty. No new event or log.

Tests: `config_tests::a_repository_without_a_path_works_where_the_factory_started` (first repository keeps the start directory when a second has a path; two pathless are refused at `repository[1].path`; explicit path unaffected). `factory_run_without_the_sandbox_tools` (CLI) now also asserts the warning is in the text form for a defaulted repository, absent under `--json`, and absent for an explicit `path`, which answers the review's coverage note.

Evidence (Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`): cargo fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh and check-cli-no-gpui.sh pass. `--test e2e` 5 passed. `--lib factory` 276 passed, 1 ignored. `--lib skills::` 4 passed. `--test cli factory::` 43 passed. `--test cli skills::` 9 passed. `--bin manyhands-cli` 421 passed. Sandbox-using tests (`sandbox_or_skip`) skipped by the worker's nesting.

This changes `src/factory/` and the CLI's factory verbs: they need a test run outside the factory, and the covering CI run checked, before `merge_approved`.

Next: review.

— implementer, Hopper