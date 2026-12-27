---
id: 01MA2P7ZQRK52AZN886868DCZS
item_id: 01MA27VT2WFKFC4HW19T9J51Q1
created_at: 2026-12-17T19:04:13.055013061Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Branch head after this comment; code commits: `05787e68` target and driver, `56afd842` golden path, `08d4ec9b` offline and new repository, `9ffb20a6` collaborator and refusals, then AGENTS.md (`docs: list the e2e target in the fast tier`, `docs: keep the fast-tier list's line breaks`).

**Checks run** (all through Devenv, `MANYHANDS_REQUIRE_SANDBOX=0`):
- `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`: pass across the whole tree, last run at `9ffb20a6` (only AGENTS.md changed since).
- `cargo test --all-features --locked --test e2e`: `5 passed`, finished in 9.1s to 9.2s (three runs). Every journey also passed alone by exact name. Sandbox tests skipped: none (this target uses no Manyhands sandbox). Fast tier and SSH targets not run: nothing under `src/` or `tests/support/` changed, so AGENTS.md's table selects none.
- `git diff --stat main...HEAD -- src tests/support .github Cargo.toml`: empty. `grep -rn sleep tests/e2e.rs tests/e2e/`: nothing. `git merge-tree --write-tree HEAD main`: clean. `git status` after `touch src/lib.rs`: clean.
- No fallback (R-1) taken: libtest runs the journeys in parallel with the signal guard and no EINTR or hang seen.

**Measurements** (K-8; factory sandbox, no other cargo command in this clone, other workers unknown; Bash `time` and libtest's `finished in`; commit `9ffb20a6` plus AGENTS.md):
| Run | wall | libtest |
| --- | --- | --- |
| after `touch src/lib.rs` (build + run) | 21.8s | 9.22s |
| run 1, nothing changed | 9.4s | 9.09s |
| run 2 | 9.6s | 9.19s |
| `golden_path::the_golden_path` | 8.4s | 7.95s |
| `new_repository::a_new_repository_shared_the_documented_way` | 4.3s | 3.88s |
| `offline::closed_and_promoted_offline_then_published` | 3.4s | 3.09s |
| `collaborator::two_clones_share_and_retire` | 9.4s | 9.02s |
| `refusals::refusals_and_a_changed_host_key` | 8.6s | 8.27s |
| `-- --test-threads=1` (serial) | 33.0s | 32.64s |
The test run (about 9s) is well under the two-minute bar. Parallelism buys 33s to 9s. For Cycle 02: `--all-features` makes `cargo test` link the desktop binary too, and the `touch` has no content change, so rustc's incremental cache reuses almost everything: 21.8s is a lower bound on a real library change. The first build of the target in a fresh clone took 1m11s (before this, the CLI binary build took some minutes more).

**Coverage** (design table; each row's result): initialize existing J1.1 pass; initialize new J2.2 pass; add a key J1.1 pass; approve the remote J1.1 pass; create ticket J1.2 pass; update ticket J1.3 pass; comment J1.4 pass (server's ticket branch holds the comment file); create/update document J1.5 pass; close J1.7 pass (main holds `closed_at:`, server's ticket branch gone); promote J1.8 pass (main holds the saved body, local branch and worktree gone); repo inspect J1.1/J1.9 pass (`operations` empty at the end); ticket list J1.6/J1.9 pass; existing repository (`identity_state` `required`, `identity-set`, `remote select` `already_applied`) J4.3 pass; changed host key J5.3 pass (stop `host_replacement_required` exit 3, server's main unchanged, `host replace`, same request finishes, `made_ready` names Q); offline then published J3 pass (`pending` and `no_publication_remote`, then main holds both after `repo sync`); collaborator J4 pass (B's poll `materialized` T and C1; A's poll `fast_forwarded` and C2 at depth 1; B's poll `closed`; `--retire-completed` `completed`, `retired`, worktree gone); refusals J5.1 (`external_change` exit 3, branch tip unchanged), J5.2 (`--ready`/`--blocked` respect the dependency), J5.4 pass.

**Record steps**: J2.4 `ok`, main `history_unknown` (as expected); J2.6 `ok`, main `current` (as expected); J4.4 T's ref `materialized` (as expected); J5.4 outcome `partial`, code `unlock_required`, exit 4, comment saved, server's tip of X's branch unchanged (U-7: not `recovery_required`). No stop step answered otherwise.

**Acceptance (K-1 to K-9)**: K-1 target, five journeys, no `sleep`; K-2 to K-6 as above; K-7 nothing else changed (empty diff above); K-8 the table above; K-9 `--test e2e` is in AGENTS.md's fast-tier list. K-10 (vh-fcpb6 closed as superseded) is the owner's, after merge.

**Platforms (R-14)**: no `cfg` gate; by reading, the target uses `run_case`, `git_home`, `cli_command` (each with a non-Unix path), UTF-8 string paths and `core.autocrlf = false` homes. The protected key's file is written with `std::fs::write` (no mode), and the CLI never unlocks it. First four-platform run is Cycle 02's.

**For the owner / Cycle 02**: the server's Git helpers inherit the test process's `HOME` and Git config (design Risks); `ticket close` needs `--confirm` on a second call only for the first request, and a stopped close is finished by sending the same request without `--confirm` (as the skill says); the comments skill's "`partial`, `unlock_required`" is outcome plus code; the Build workflow's list (`.github/workflows/build.yml:127`) needs `e2e` (a factory worker may not edit it); the owner reruns the timing outside the factory only if wanted (it is under two minutes here).

— implementer, Hopper
