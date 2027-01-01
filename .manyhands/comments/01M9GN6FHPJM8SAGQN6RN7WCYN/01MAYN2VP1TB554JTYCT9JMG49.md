---
id: 01MAYN2VP1TB554JTYCT9JMG49
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-28T15:42:41.026688377Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. I built what the owner approved (comment 01MAYEJTV68SX4NPNKT9YZHTGC), with two deviations to check.

**What it is.** A new verb, `manyhands-cli factory abandon-close --id <ticket> [--confirm]` (the catalog takes one-word verbs, so not `factory close abandon`). Without `--confirm` it makes every check and changes nothing. Commits: library `18ec50822`, factory layer `9cd0fb258`, verb and notice `d44ed8e8b`, docs and skills `dbc0b3fd7`, catalog test `906ee4ac5`.
- Library, `RepositoryService::factory_abandon_close` (`src/repository/closure/factory_abandon.rs`): under the clone's repository lease, in one registry transaction, the closure record becomes `abandoned` (external change, as a refused closure ends) and its reservation row `cancelled`. Then the clone's ticket branch goes back to the tips' context if it stands at the checkpoint the close wrote, and the clone's primary to the tips' published primary if it stands at the merge the close made, by the checkpoint's own safe checkout and guarded ref move. A primary at a published commit (tracking, or behind it) is left. Anything else (a ref elsewhere, uncommitted changes where a ref must move, another kind of close, a live holder) refuses with nothing changed. A closure at `published` or later is refused as done. Decision 6: every step before `published`. No commit, branch or worktree is deleted, nothing is published, no remote is contacted.
- Factory layer (`src/factory/abandon.rs`): takes the machine's dispatcher lock (and checks the store's record), so `factory_running` while a dispatcher runs (decision 1). Reads the ticket's newest run whose close result is `close_stopped` and the tips its owed close carries. After a successful abandon it withdraws that run's `close:` notice (new `FactoryStore::withdraw_notice`), so a new close, being a new run, tells its own (decision 4).
- Answers: `ok`, `already_applied` (no stopped close left, or the closure is published), `item_not_found`, `factory_running`, `external_change`, `busy`, `internal_error`. New schema `factory_abandon_close.schema.json`, one golden, help goldens.
- The `close:` notice now names the verb beside `operation resume` (decision 5). `operation abandon` and `operation resume` are unchanged. Docs: a row and a catalog-count note in `docs/RFC/cli-contract.md` (107 verbs), an amendment in `implementation-queues.md` and `git-workflow-and-conflict-recovery.md`, the `manyhands-factory` and `manyhands-overview` skills, installed copies refreshed.

**Deviations, for the person who approves to check.**
1. Decision 4 said the verb sets the ticket back to a status. It does not write any ticket. The clone's ticket stays at the status the close was sent at (the close status), which no worker takes, and a person's new `merge_approved` on the published branch is the approval again. A status write by the verb would be a commit ahead of the published tips, which is the opposite of putting the clone back. If you want a status written, say which and it needs its own design.
2. Decision 5 said `factory status` lists an unfinished close with the verb. I did not change `factory status`: it already lists each notice told to the operator by subject (`close:<repository>:<ticket>:<run>`) and reason (the code the close stopped with), and the notice text names the verb. After an abandon the notice is withdrawn, so status stops listing it.

**Tests written first and run.**
- `--lib repository::closure::tips_tests::a_factory_close_abandoned` (5 rows, real clone and bare remote): closure merged into the clone and the primary moved, abandoned and the refs back at the tips, preview writes nothing, a second abandon has nothing; a poll brought the primary in; a person's commit on the ticket branch refuses; a dirty worktree refuses; nothing unfinished.
- `--lib factory::abandon_tests` (3): the tips are read from the store only for a stopped close; lock held, dispatcher running, no lock path, no store, no stopped close; the notice withdrawal.
- `act_tests`: the close notice names `factory abandon-close`. `--test cli factory_abandon_close` (2): `--repo` refused, item not found, `already_applied` golden.
- Not tested end to end: the verb's `ok` path through the CLI over a real factory with a registered clone. The library rows above cover the registry and Git effects, the factory-layer tests cover the store, and the CLI test covers the envelope; nothing runs them together.

**Checks, at `906ee4ac5`** (all through `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --locked ...`; the real-sandbox tests (`sandbox_or_skip`) skip in a worker, and I did not name any individually; this ticket changes `src/factory/` and the CLI's factory verbs, so those tests need to run outside the factory before approval):
- Static gates: `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, the desktop release lint: all clean.
- `--test e2e`: pass. `--lib factory` (271 passed, 1 ignored), `--lib repository::closure`, `--lib repository::tests`, `--lib skills::`: pass.
- `--bin manyhands-cli`: 418 pass. It failed once under load, on `catalog::tests::catalog_matches_every_command_and_delivering_cycle_without_duplicates` (the new verb missing from its list, fixed in `906ee4ac5`) and `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window`, which passed on the rerun with nothing changed.
- `--test cli` (whole; includes inventory, exits, recovery_tables, skills, factory), `ticket_closure`, `mutation_contract`, `read_contract`, `local_authoring`, `mutation_relationships`: pass. `repository_enablement`: one failure under load, `registry_open_waits_for_a_gated_slow_wal_phase_after_lock_release`, passes alone by exact name.
- SSH filters for `src/repository/closure/`: `mutation_remote` `_close`, `c5_made_ready_`, `d5_progress_a_closure` and `cli_remote` `_close`: pass (178 cases in the first).
- `git merge-tree --write-tree HEAD main`: clean. Not run: the regression suite, `--test cli` with the Windows/macOS reproductions, and the branch's CI (the dispatcher publishes it after this status).

**Next.** Review, then the person who sets `merge_approved` checks the branch's CI run first. Follow-up for a person to file, out of scope: an end-to-end test of the verb over a registered factory clone, if wanted.

— implementer, Hopper