# Wave 07 Cycle 08b Execution Ledger

Ticket: vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`), branch `manyhands/ticket/01M9N86QJSJ10BE2TRAESHVF84`. Cycle document `01M9QK1TV23VAFTNN203FP6AAA`, design `01M9QK1W57D2MTS6FPKBV1XZ0F`, plan `01M9QK1XFEC4SWWNX1CSN7RQCS` (approved at revision 3, decision 18; revision 4 at `918744c7`, `0450a3a3`, `11f63291`). This ledger is not a managed document. Evidence files: [the evidence folder](2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/).

Execution: inline, operated by the planning session with the owner (decision 20). Implementation authorized 2026-12-13 (decision 21). Named edit E-1 approved (decision 19).

## Baseline

- 2026-12-13, Task 0. `origin/main` `e70c5f73`, already merged into the branch as `d858f494` (planning, merged not rebased); Task 0's merge was a no-op. Branch HEAD before Task 0's commit: `22fdc4d8` (the planning comment).
- The design's citations B-1 to B-20 were checked by the round 1 and round 2 reviews at `d858f494`; no code has changed on main or the branch since (the branch's later commits are comments).
- The four first tickets, read from the main checkout: vh-yh1jn (`01M98Y33A9XWTGT5AVCRQC1VZ1`, `e9ba04ec`), vh-bctbr (`01M98Y320YWRV7NWKMAR3STDR8`, `a7c4f6a4`), vh-gpypt (`01M8QCNPZKYDYKN2QZCFR3GBGB`, `75ac15e1`, type `defect`) and vh-dbkt0 (`01M8PS0TPK4CSRECKJF9DSMD9J`, `504ee7fb`, its dependency closed): each open, unblocked, in no queue, with no priority or assignee; each local worktree clean and its branch equal to the published one.
- The hub follow-up filed: vh-wfzzd (`01M9QRP7TAYA36FSBQ60CECYSS`), depending on this ticket, with the Cycle document's obligations 1 to 5 on it; published.
- The agent's CLI: `target/debug/manyhands-cli` in the main checkout, built from main at or after `9bddbe1a` (main has changed no `src/` since).

## Corrections

None yet.

## Rulings

None yet beyond the design's R-1 to R-26.

## Setup

### Task 1: the stable build (vh-v8ktz, `01M9QRSTZ0WAXBS3GVBD8RDFZ2`)

- Ticket created 2026-12-13, a child of this ticket, worked in normal mode in `.manyhands/worktrees/01M9QRSTZ0WAXBS3GVBD8RDFZ2` (cut from main `e70c5f73`).
- Red: with E-1's two cases added to `packaging/nix/tests/source-filter.nix`, `nix build .#checks.x86_64-linux.source-policy` failed at evaluation (`assertion '(valid && allListedFiles)' failed`); the same check of the committed revision evaluated (`nix eval` of its `drvPath`), so the two cases are what turned it red.
- Green: after the filter change (`included`: `.json` under `src/`, and `.png` under `src/desktop/brand/` for the desktop), the policy check built (`/nix/store/g3pb0gdn…-manyhands-source-policy`, 41 s) and `nix build .#manyhands-cli` succeeded in 2 min 48 s (13:18:40 to 13:21:28 UTC), licence-notices step included: `/nix/store/kk17nznyha9a1c6k5bbmcisvw74g6lvx-manyhands-cli-0.2.2`, whose `factory --help` lists the nine factory verbs. Design U-2 settled: nothing else was missing.
- Commit 1 `cbdee0e4` (the filter and E-1), published on the ticket's branch.
- Commit 2 `cc034398`: `devenv.yaml` input `manyhands` at `github:vhodges/manyhands/cbdee0e4e68e1493c4e091468fc0c3a724359982`; `devenv.nix` adds its `manyhands-cli` under `lib.optionals pkgs.stdenv.isLinux`; AGENTS.md's Development bullet; `devenv update manyhands`. `devenv.lock`: new nodes `manyhands` (`cbdee0e4`) and `nixpkgs_2`; no locked revision moved (the shell's `devenv-nixpkgs` `c2f38fe7` is now node `nixpkgs_2`, and node `nixpkgs` is the flake's `c7def046`, already in the lock).
- Checks: in the worktree's Devenv shell, `readlink -f "$(command -v manyhands-cli)"` is `/nix/store/kk17nznyha9a1c6k5bbmcisvw74g6lvx-manyhands-cli-0.2.2/bin/manyhands-cli`, the same path as the build of the dirty tree; `devenv shell -- cargo check --all-features --locked` passed (62 s, cold `target/` in the worktree).
- Published at `cc034398`.
- Independent review (Sonnet): no Blocking; Important: the pinned build shadows a bare `manyhands-cli` in the Devenv shell (answered by `42bf13ff`: AGENTS.md says not to run it on this machine's own registry), and the pin needs the branch closed by a true merge; Minor: the filter's `src/` prefix is redundant, only positive cases were added (the approved edit), the desktop package was not built.
- The owner approved on 2026-12-13; status `done`; `ticket close` merged it into main at `ea5d85c0` (published, cleanup complete); `cbdee0e4` is reachable from main.

### Task 2: the account's checkout and Devenv

- The owner, as `deckhand`: `git clone git@github.com:vhodges/manyhands.git ~/manyhands` (at `ea5d85c0`), `tmux new -s factory`, `devenv shell`. The first shell took under a minute: it downloaded the `devenv-nixpkgs` (`c2f38fe7`), `nixpkgs` (`c7def046`) and `devenv` tarballs and built only the shell's small derivations; the pinned CLI was already in the store. Design U-1 settled.
- Over SSH, inside the checkout's shell: `manyhands-cli` is `/nix/store/kk17nznyha9a1c6k5bbmcisvw74g6lvx-manyhands-cli-0.2.2/bin/manyhands-cli` (the pin); Claude Code 2.1.291; OpenCode v2.2.1; `bwrap`, `pasta`, `ip`, `devenv` (2.4.1), `opencode` and `claude` all resolve under `/nix/store`.
- `factory check` before setup ([evidence](2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/task2-factory-check-before-setup.json)): every sandbox row and the eleven probes `ok`; `harness:claude`, `harness:codex` and `harness:opencode` `ok` (each program answered `--version` in a harness sandbox: design U-5 settled for the dispatcher's `PATH`); the three logins `missing`; `key` `skipped` (not set up); `nix_daemon` `ok` because no `factory.toml` says `true` yet; `ready` false.

### Task 3: `factory.toml`, setup, logins and approval

- The owner ran `factory setup` once: the factory directory and its `clones`, `data`, `logs` folders made 0700 and a commented `factory.toml` written 0600; it stopped at `invalid_configuration` (`operator`, `repository` missing), as expected.
- Worker names chosen by the owner, 2026-12-13: computing pioneers, without spaces; the agent picked `Hopper` (implementer), `Dijkstra` (reviewer) and `Lovelace` (closer) (R-6 amended).
- The agent wrote `factory.toml` over SSH after the owner's OK (decision 17), keeping mode 0600 ([evidence](2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/task3-factory.toml)). `factory check` then read `nix_daemon` `ok` because "the Nix daemon says the operator is not trusted".
- The owner: `factory login --harness claude` kept a token (`login:claude` `ok`). `factory login --harness opencode` (method "Codex device code (legacy)") answered `unlock_failed`, "the sign-in left no login that can be kept": see Findings, F-1.
- The owner: `factory setup --key ~/.ssh/id_ed25519` registered and selected key `01M9QX8ZYPP5EX1HHRNX63NYYQ` and stopped at `clone_missing` with the `git clone` command; the owner ran it; setup again (host and CI rule approved at the terminal): repository `manyhands` `state=ready`.
- `factory approve` listed exactly the four definition files, each `added` ([evidence](2026-12-13-wave-07-cycle-08b-running-the-factory-evidence/task3-factory-approve-list.json)); each digest equals the BLAKE3 of the file on main (`b3sum` of `git show origin/main:<path>`): closer `6709b4c7…`, implementer `9f0ab842…`, reviewer `38b2c3f6…`, workflow `1362ffe7…`. The owner approved all four with `--digest`; the list is then empty.
- `factory check` after approval: `ready` true; `key` `ok` ("the key needs no passphrase, and every repository's host is approved"); `login:claude` `ok`; `login:opencode` `missing`; `definitions:manyhands` `ok`, "served by implementer, closer; reviewer is paused, its harness is not one this machine can run" (no OpenCode login yet).

### Owner decisions in execution

- 22 (2026-12-13): named edits E-2 and E-3 approved (`factory::login_tests::the_host_keeps_what_it_redacts` and `::the_login_is_kept`, rows and cases added).
- 23 (2026-12-13): the OpenCode fix's test gate is the static gates and the login tests by name, not the whole fast tier; the end-of-Cycle full suite covers the rest.
- 24 (2026-12-13): finish setup and approval, and start the factory only once OpenCode is signed in.

## Runs

One line per factory run: run, ticket, agent and worker, start and end (UTC), end and outcome, guard answer, published commits, evidence file.

## Journeys

| Journey | Tickets and runs | Evidence | Result |
| --- | --- | --- | --- |
| 1 | | | |
| 2 | | | |
| 3 | | | |
| 4 | | | |
| 5 | | | |
| 6 | deferred (decision 3) | vh-wfzzd | deferred |
| 7 | | | |

## Measurements

The design's Part G, one row per item, filled as the runs show it.

## Findings

Defects and gaps the runs and this Cycle's planning show, each with its ticket ID once filed.

- Planning: the flake's source filter leaves out the JSON the CLI compiles in (fixed in Task 1's ticket).
- F-1, Task 3: every real OpenCode login is refused. Root cause (systematic debugging): the login stage's sign-in and export both exited 0, and `factory login` refused the export because it was not a JSON object (`src/factory/login.rs:641`). OpenCode 2.2.1's `--standalone auth export` prints a JSON list of credential records (`[]` with none stored, checked in a scratch home; a real sign-in by the owner in a throwaway home printed `list` of 1 record with keys `id`, `integrationID`, `label`, `active`, `value` {`type`, `methodID`, `refresh`, `access`, `expires`, `metadata`}). `KeptLogin::read` (`:162`) and the RFC's Cycle 07b amendment assumed an object too; Cycle 07b's scripted tests printed an object and its real run never kept an OpenCode login. Fixed by vh-dwg5b (`01M9QXCBJHWZWHWNPPBQB7XQHB`, R-7): red (E-2 refused the list shape, E-3's sign-in errored), fix `19fe891d`, green (`factory::login_tests::` 5 passed, `login_answers_each_case_of_its_design` passed; fmt, clippy and check clean). Pin moved in the same ticket (`921a646f`: `devenv.yaml` to `19fe891d`; `devenv.lock` changed that revision only; the shell's `manyhands-cli` is `/nix/store/2q5yncsd6dmfdzfpl8j2qm0gj3qzd990-manyhands-cli-0.2.2`, which holds the new refusal text, the old pin not); a test comment corrected after review (`510f4e7f`). Independent review (Sonnet): no Blocking or Important; Minor: the stale comment (fixed), a non-credential list pinned only through `KeptLogin::read` (left; same function). The owner approved; `ticket close` merged it at `4790b8fb` (published); `19fe891d` is reachable from main. Open until the first reviewer run: that OpenCode's `auth import` takes the list it exports.
- Task 3: the owner's own OpenCode service held its managed port (49374) and a plain `opencode auth export` could not start it; `--standalone` works. Not a factory problem.
- Planning: `skills/manyhands-factory/SKILL.md:286` (the operator resolves a park in the factory clone) and `:299` (never run Git in the factory's clones) disagree (design R-24); to file in Task 15.

## After-merge suite

Task 17.

## Review and closure

Task 18.
