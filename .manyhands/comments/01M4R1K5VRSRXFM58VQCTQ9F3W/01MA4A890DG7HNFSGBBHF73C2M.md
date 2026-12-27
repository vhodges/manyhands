---
id: 01MA4A890DG7HNFSGBBHF73C2M
item_id: 01M4R1K5VRSRXFM58VQCTQ9F3W
created_at: 2026-12-18T10:13:13.824301836Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
## Review-ready

Wave 08 Cycle 02 is review-ready at `88559b60` plus this status and comment. Status `review`. The ledger, `docs/plans/2026-12-17-wave-08-cycle-02-ci-and-regime-execution.md`, has every run, count, finding and ruling.

What changed: `.github/workflows/ci.yml` (new), `.github/workflows/regression.yml` (new), `.github/workflows/build.yml` (reworked), `scripts/check-toolchain.sh` (new), `packaging/tool-versions.env` (comment), AGENTS.md (Development with "The area's own tests", Testing Strategy, CI, Factory workers), `.github/CONTRIBUTING.md`, `README.md`, `packaging/README.md`, and the project-only skills `implementing-a-cycle`, `planning-a-cycle`, `review-cycle-docs`, `working-on-a-ticket` with their references. No Rust, no test, no published skill changed.

Acceptance (the Cycle document's table):

- K-1, the CI workflow: green on its first push, cold, 5 min 33 s (lint 329 s, e2e 147 s): https://github.com/vhodges/manyhands/actions/runs/50179348059 . Every later branch run green; the latest covering a change CI does not ignore: https://github.com/vhodges/manyhands/actions/runs/50187867648 (`a6c674d1`). Local warm estimate: clippy 111 s, e2e 60.5 s for the crate at `-j4`. The warm number comes from main's second run after the close.
- K-2, the regression workflow: on the branch through Build's regression suite (departure 5), https://github.com/vhodges/manyhands/actions/runs/50184697828 . Linux x86_64 ran every target in 274.8 min: all green but two factory real-sandbox tests (vh-pb7rv), all 1535 SSH cases passed, the real sandbox starts on the runner, the desktop release lint passed. The first Regression run on main follows the close.
- K-3, Build: two dispatches with the owner's approval on `93b96de4`. CI suite, https://github.com/vhodges/manyhands/actions/runs/50184686463 : Linux x86_64 green (9.2 min), Linux aarch64 green (4.6 min), macOS clippy red (vh-fq505; e2e and the desktop lint green), Windows clippy and desktop lint red (vh-g2tw6) and one e2e journey red (vh-8ntfh). Regression suite: Linux x86_64 as K-2; Linux aarch64 every target run in 343.6 min, the same two failures (vh-pb7rv), then the job's 345-minute timeout cancelled its desktop lint (on vh-necew); macOS 296 min, 73 failures (vh-8wpw1); Windows no test compiled (vh-648rh). No failure is this Cycle's workflow or script (R-14): on every platform the matrix, the inputs, the credentials, the pinned Rust and the toolchain check worked.
- K-4, one toolchain: `devenv shell -- sh scripts/check-toolchain.sh` exit 0; with the pin changed to `0.0.0`, exit 1 and its message; the step passed in every CI and Build job, Windows' through `shell: bash`.
- K-5, build time: the cold CI times and the local estimate above; the warm times after the close.
- K-6, the regime written: the diff; the plan's `grep` finds no rule of the old regime (its five hits: the transition rule, three lines about the nightly run after merge, and Release's own dispatch in `packaging/README.md:39`).
- K-7, the area table: every concrete filter checked with `--list` (counts in the Task 5a comment); `runtime`, `canonical`, `forge`, `drafts` and `mutation_remote`'s `pin`/`replac` tightened, with coverage unchanged.
- K-8, Cycle 01's obligations: `--test e2e` in Build's CI suite; the table selects `e2e` for `tests/support/ssh_*`, the transport, `runtime` and the CLI; no serial fallback was taken (`e2e` is a parallel libtest target); the published skills needed no correction (departure 4); L-5 is in Testing Strategy.
- K-9, vh-fdp7z: its "1 h 36 min" line is gone with the old text; the comment on vh-fdp7z follows the owner's approval, as the plan says.

Commands run: locally, through Devenv, at `93b96de4` (no Rust changed after): `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `sh scripts/check-toolchain.sh`, `sh scripts/check-cli-no-gpui.sh`, all exit 0; `cargo test --locked --test e2e` 5 passed; the skills area's tests, rerun after the last skill edit, `--lib skills::` 4 passed and `--test cli skills::` 9 passed. `actionlint` 1.7.12 with `shellcheck` 0.11.0: no finding on the three workflows. `git merge-tree --write-tree HEAD origin/main`: clean (`origin/main` `729062f9`, already merged).

Not run here: the Regression workflow itself, which GitHub dispatches only from main (F-11); the first nightly or dispatched run on main follows the close.

Review: round 1, a fresh reviewer on the whole branch against the three documents: 0 Blocking, 2 Important, 9 Minor; fixed in `9b22e585` except finding 5 (vh-2cp89) and 11 (vh-qg7ez). Round 2 (re-review): all resolved, 3 new Minor, fixed in `a6c674d1` and confirmed.

Follow-on tickets, filed and published with the owner's go-ahead: vh-g2tw6 (Windows clippy), vh-fq505 (macOS clippy), vh-8ntfh (Windows e2e retirement), vh-648rh (desktop tests on Windows), vh-2cp89 (suite steps after a failed toolchain step), vh-qg7ez (area-table rows for fixtures), vh-a7mda (two skill clarity points), vh-pb7rv (two real-sandbox tests on Linux runners), vh-8wpw1 (73 macOS regression failures). Not filed, for the owner: `actions/checkout@v4` and `actions/setup-python@v5` run on Node.js 20, which GitHub now forces onto Node.js 24 with a warning (Release has the same pins).

After the owner's approval: status `done`, the comment on vh-fdp7z (K-9), then `ticket close` with its preview shown first. After the close: main's second CI run (the warm number, K-5); the first Regression run on main (K-2); Cycle 02's boxes in the Wave 08 document.