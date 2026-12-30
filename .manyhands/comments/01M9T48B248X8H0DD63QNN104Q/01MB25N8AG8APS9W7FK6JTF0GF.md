---
id: 01MB25N8AG8APS9W7FK6JTF0GF
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-30T00:30:04.258920165Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review (comment 01MB23PZFGSFKMPRAKCJF9ESRA): the owner's q6 default is built. Commit "Work in the directory the factory started from when a repository has no path".

What changed: the command line records the directory it was started from (`start_factory_in`, in `open_service`). `read_factory_config` then gives a file's only repository that has no `path` that directory as its clone (`default_clone_to`; `RepositoryEntry::path_defaulted` marks it). `factory run` prints a warning to stderr at startup for each such repository. Template and the `manyhands-factory` skill (`skills/` and installed copy) say it.

Two choices for the owner to confirm or change:

1. With several `[[repository]]` tables, one directory cannot be every clone, so each without a `path` keeps `clones/<name>`. Only the sole repository defaults to the current directory.

2. The warning is for the human form only: with `--json` stderr must stay empty (the CLI's contract, asserted by `factory_run_without_the_sandbox_tools`), so JSON runs print none.

Evidence (Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`): fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh pass. `--test e2e` 5 passed. `--lib factory::` 259 passed, 1 ignored (earlier load-sensitive failure did not recur). `--lib skills::` 4 passed. `--test cli factory::` 43 passed; `--test cli skills::` 9 passed. `--bin manyhands-cli` 421 passed. New test: `config_tests::the_only_repository_without_a_path_works_where_the_factory_started`. Sandbox-using tests skipped by the worker's nesting. This changes `src/factory/` and the CLI's factory verbs: they need a run outside the factory before approval.

Next: re-review.

— implementer, Hopper