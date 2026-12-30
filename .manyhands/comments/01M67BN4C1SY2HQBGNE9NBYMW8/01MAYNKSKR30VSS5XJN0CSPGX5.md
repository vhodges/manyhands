---
id: 01MAYNKSKR30VSS5XJN0CSPGX5
item_id: 01M67BN4C1SY2HQBGNE9NBYMW8
created_at: 2026-12-28T15:51:55.886350709Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, after the owner's answer.

**Owner answer.** Comment 01MAYEYWM5EAFBQ782B802TKQP (option a): the tests present meet the acceptance criteria. So the offered-action library tests at the three sites, plus the one SSH case `c4_comment_untrusted_host_offers_its_approval` for recovery to publication, stand; no further SSH case is added. No code changed in this run.

**Main moved** since the last evidence (main's code reached the branch by merge), so I reran on the current HEAD, through Devenv with `MANYHANDS_REQUIRE_SANDBOX=0`, all green: - `cargo fmt --check`, `cargo check --all-features --locked`, clippy `--all-targets --all-features -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`. - `--test e2e` (5 passed). - `--lib repository::mutation` (237 passed, includes the `bind::comment_tests` and `bind::conflict_tests` host-action tests), `--lib repository::comment_publication` (46), `--test comment_publication`, `--test read_comments` (24). - `--bin manyhands-cli a_comment_stopped_for_an_untrusted_host` (1 passed: the `next:` line).

**Skipped tests.** The sandbox-dependent tests (`sandbox_or_skip`, all in `src/factory/`) are the only ones that skip in a worker. None of the selections above reach `src/factory/`, so none skipped here. I did not rerun the SSH cases: no SSH-harness code changed since their green run (`mutation_remote c4_comment_`, `cli_remote c4_collaboration_`, `c4_conflicts_`, per comment 01MAW3YHFQ0WR7PJ341Q3PEFSC and 01MAW99QB8G6VJ54ZK6RGMJGGV).

Not run: the CI run, which follows publication.

— implementer, Hamilton