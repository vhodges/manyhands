---
id: 01MAYMMEESH85PK999P0KB4CNT
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T15:34:48.877334962Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented as the owner approved it (comment 01MAYDQ92SG229QZE6RBE867DZ: all proposals, `factory resume` as a new verb). Branch head 5cd8ba128, main is an ancestor, `git merge-tree` is clean.

**What changed**

- A harness gets `login_refused_patterns` (config key, matched as `rate_limit_patterns` are: a built-in's error event only, any line for a custom harness). Defaults: Claude (invalid API key, expired OAuth token, `authentication_error`, `/login`, 401), Codex (401, unauthorized, sign/log in again, refresh token), OpenCode (401, unauthorized, invalid API key).

- The host ends such a run `login_refused` (after the pack, unless it was rate limited or the host ended it). It reached the host but counts for nothing: no backoff, no stuck mark, so the ticket stays the agent's. Its end writes one row of a new `login_refusals` table (migration `login_refusals`) and owes one operator notice, subject `harness:<name>`, reason `login_refused`, naming the harness, `factory login --harness` and `factory resume --harness`.

- The pause covers every agent of the harness for every repository (new pause reason `login_refused`, after the agent's own reasons and `harness_unavailable`); `factory status` and the `paused` events show it. The per-(agent, repository) pause notice is not told for this reason, so the operator gets the one notice.

- It ends at the next `factory login` that keeps a login, or at the new `factory resume --harness <name>` (a read, no lock, `ok` with `lifted` true, else `already_applied`). Either also forgets the notice so a later refusal is told again.

- Decision 15: a worker can forge its harness's event; that pauses its own harness's agents and tells the operator, nothing more. Written in the RFC (`docs/RFC/implementation-queues.md`) and the config template.

- Contract: `factory_resume` schema and golden, catalog (107 verbs, 100 data roots), `factory_status` schema enum, `docs/RFC/cli-contract.md` rows and counts, `skills/manyhands-factory`, `skills/manyhands-overview/references/autonomy.md` (resume is "show, then wait"), installed copies refreshed.

- Not done, as agreed: the transient network failure (`EAI_AGAIN`) is a follow-on ticket; vh-ryq8w (option 3) and vh-zjzva are separate.

**Tests (written first or with the change)**

- `factory::rails_tests::the_rails`: new row "a login its provider refused": run ends `login_refused`, not counted, no backoff, no stuck mark, harness paused, no run for three more ticks, one notice told under `harness:claude`, a lift answers true then false and forgets the notice, the agent is served again.

- `factory::pause_tests::skips_and_pauses`: four rows (both agents paused, other harness untouched, `harness_unavailable` first, agent's own reasons first).

- `factory::harness_tests::the_built_ins_tell_a_refused_login`, `factory::config_tests` (key parses, invalid patterns), `factory::host_tests::a_rate_limit_ends_the_run` gained two rows (event + exit 1 ends `LoginRefused`, exit 0 does not); that one is a real-sandbox test and skipped here.

- `dispatcher::tests::a_kept_login_lifts_the_pause_of_a_refused_login` (bin), `tests/cli/factory.rs::factory_resume_lifts_a_refused_logins_pause`, plus the inventory, catalog, help golden, skills autonomy and schema checks. Migration and pause-reason tables in `records_tests`, `store_tests`, `check_tests` updated.

**Checks run (in the worker, `MANYHANDS_REQUIRE_SANDBOX=0`)**

- Static gates: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, desktop release clippy: all pass.

- `cargo test --locked --test e2e`: 5 passed.

- Area: `--lib factory`: 268 passed, 1 ignored. `--test cli`: 561 passed. `--bin manyhands-cli`: 419 tests; `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window` failed once under load and passed on two reruns alone (12/12), unrelated to this change. `mutation_contract` 54 and `read_contract` 75 passed.

- Skipped here (need a real sandbox): the `sandbox_or_skip` tests, which include the host_tests rows above. This ticket changes `src/factory/` and the CLI's factory verbs, so those tests should run outside the factory before approval. `tests/cli/factory.rs` has no remote cases to run (`mutation_remote` and `cli_remote` are not touched).

**Next:** the reviewer; the owner should run the sandbox tests outside the factory and check the branch's CI run before `merge_approved`.

— implementer, Hamilton