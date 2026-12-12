---
id: 01M9NRFN9CJCCSKDW1X34C96NV
item_id: 01M91AMDW6D69V6X1Z3MVZVDBR
created_at: 2026-12-12T18:33:17.292302832Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 6 (Tasks 3 to 6), 2026-12-12. Each task was implemented test-first by a Sonnet implementer and reviewed by a fresh reviewer (spec and quality); every review approved with no Critical or Important finding, and the Minor findings are carried to the final review in the ledger.

Task 3 (`e18c2028`): `RepositoryService::selected_key_readiness` (the selected key judged now, an OpenSSH key without a cipher, or held by the local ssh-agent, else needing a passphrase) and `RepositoryService::publication_authorities` (the publication remote's SSH authorities, fetch and push). Tests: `repository::keys::registry::tests::the_selected_key_readiness`, `repository::read::credentials::tests::the_publication_authorities` (red by not compiling, then green).

Task 4 (`ab98f078`): the library's `key` and `definitions:<name>` rows (`SetupFacts`, `HostState`, `SetupCheck`, `setup_checks`, `setup_ready`, `gather_setup_facts`), in K-3's order with plain-words reasons, from the same survey `factory status` uses. Tests: `factory::check_tests::the_setup_checks`, `factory::check_tests::the_setup_facts_are_gathered`.

Task 5 (`42a30c45`): `factory check` opens the factory's own data and store only once both exist, appends the rows after the harness rows, and `ready` needs `key` ok and a served repository once set up; `factory run`'s start check is unchanged. Tests: the binary's `check_reports_the_setup_checks_once_set_up` and `the_setup_rows_read_the_factory_s_own_data` (new), E-5, E-6, E-7's two users of `check_with`; the CLI's `factory_check_without_the_tools` (E-8) with the golden regenerated at 25 rows.

Task 6 (`1de90b6f`): worker clones get `gc.auto = 0` and `maintenance.auto`, `gc.writeCommitGraph` and `fetch.writeCommitGraph` false, through one helper shared with `factory setup` (decision 10). Tests: E-13 (`factory::worker_tests::the_clone_is_local_only_and_commits_as_the_worker`, red then green) and the other callers of `prepare_worker`.

Static gates clean after each task. The fast tier and the eleven SSH-harness targets run once at Task 11. Next: Task 7 (factory mode in the working-on-a-ticket skill and AGENTS.md's worker rules).