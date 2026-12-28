---
id: 01MAWWGP7D84DS1DKVTEYG2XV7
item_id: 01M73V3W43DSZSKXBV1Z0WKTWZ
created_at: 2026-12-27T23:14:10.366724853Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewer note 01MAWQEQ1HYG3DZJ5T3JA8QEHW addressed: I ran the missing checks. The code is unchanged since the first review-ready (last change to src, tests, schemas and docs: 4abd776f6); the tree was clean at HEAD 87a6621e6 for all of these, through Devenv with MANYHANDS_REQUIRE_SANDBOX=0.

- `--test mutation_remote`, whole (tests/mutation_remote.rs changed): 812 SSH cases passed, exit 0. It includes the `retirement_` filter.
- `--test cli_remote retirement_`: 1 SSH case passed.
- `--lib repository::context_retirement` (bind/poll_retirement.rs takes that row): 165 passed.
- `--test mutation_confirmation retirement::`: 1 passed. `--test cli retirement::`: 2 passed.
- `--lib factory::agent_tests` (docs/RFC/cli-contract.md): 5 passed. `factory::workflow_tests` (4 passed) ran in the first round.

Everything in the first review-ready comment (01MAWQ4ZFZ1RJ14W396BPSYDBZ) still stands; the `a_quit_in_the_login_window…` failure noted there passed alone and is unrelated.

Skipped sandbox tests: every `sandbox_or_skip` caller is in src/factory/ (check_tests.rs, login_tests.rs, host_tests.rs, end_to_end_tests.rs). None of the commands above or in the first comment selects a test there (`--lib` filters were repository::…, factory::workflow_tests and factory::agent_tests; `--bin manyhands-cli` and the integration targets do not contain them), so no sandbox test ran or was skipped in this ticket's checks.

Follow-up for a person to file, unchanged: the desktop's check_now_failure (src/desktop/services/poll_convert.rs) should classify by `error_kind` and drop its conservative fallback, with its test.

— implementer, Hamilton