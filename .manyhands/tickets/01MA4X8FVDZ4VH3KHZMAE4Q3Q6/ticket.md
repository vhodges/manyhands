---
slug: vh-bj81s
deps:
- 01M6RAA5FF2FN3M52QS8TW409W
cycle: '04'
wave: '08'
id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
title: 'Wave 08 Cycle 04: The regression suite passes on every platform'
type: cycle
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:23:04Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Wave 08 Cycle 04 (docs/Waves/wave-08-fast-feedback.md). Planned with the owner in chat on 2026-12-18: Wave 08 gains Cycles 04 to 06, in the owner's order of priority: the platform failures first, then coverage tooling and a smaller test set for the slow platforms, then the platforms' speed. The Wave document's sections for them are added in its next save. The owner is content with the local regression suite (22 min 50 s) and the 11 SSH-harness targets (10 min 7 s) as Cycle 03 left them, and wants them kept from creeping back up. Depends on Cycle 03 (vh-necew), whose nextest profile and Build workflow this Cycle uses.

Owner decisions of 2026-12-18 for this Cycle: (1) Before any fix, Build gains an optional nextest filter input and splits its Windows and macOS regression runs across several jobs with nextest's `--partition` (the repository is public, so the extra hosted jobs cost nothing). One split run then lists every Windows failure (only 1,749 of Windows' 8,525 tests have run so far), and filtered dispatches check each fix in about 20 to 30 minutes. Each dispatch still needs the owner's approval. (2) The tickets below fold into this Cycle.

Folds in: vh-nnt39 (Windows' failures; its speed part is Cycle 06's, which closes it), vh-8wpw1 (73 macOS failures), vh-8ntfh (Windows: e2e's collaborator retirement refused), vh-g2tw6 (Windows clippy), vh-fq505 (macOS clippy), vh-ve2se (a desktop confirm test on GitHub's Linux runner and macOS), vh-pb7rv (two factory real-sandbox tests on GitHub's Linux runners) and vh-2cp89 (suite steps after a failed toolchain step).

Evidence gathered on 2026-12-18, from Cycle 03's Build run 50295750329 on `775733e8` (nextest) and Cycle 02's Build run 50184697828 on `93b96de4` (cargo test):

- Windows: 145 of its 237 failures fail at one fixture line, `src/repository/local_sync/record_tests.rs:125`, where observing an item answers `ExternalChange`. Research the same day traced it to the observation's first read: `git_image` (`src/repository/local_sync/observe.rs:127-138`) compares libgit2's worktree path (`C:/…`) with the stored canonical path (`\\?\C:\…`) without canonicalizing it, where `src/repository.rs`'s worktree check canonicalizes first for this very reason; `observe_tests::git_change_between_sessions_is_external_change` shows the second read is never reached. This looks like a product defect on Windows, not a test's assumption, and the refused retirements may be the same mismatch (paths built from `commondir()` against a verbatim root). Line endings are not the main cause: all 235 Windows library failures were run on Linux with `core.autocrlf=true`, as GitHub's Windows runners set it, and 232 passed. The other 3 fail on Linux with that setting and pass without it: enable answers "initialization requires a clean worktree" (`src/repository/closure/run_pull_request_lifecycle_tests.rs:1029`), and `src/repository/context_retirement/acceptance_tests.rs:381` compares bytes. Two factory tests read the RFC through `include_str!`, which the Windows checkout gives CRLF line endings. About five pass `\\?\` paths to `cmd /C mklink`. At least 18 poll retirements answer `refused` where the tests expect `retired`, as vh-8ntfh's journey does.
- macOS: 37 of the 44 desktop failures are one button, `managed-choose`, that GPUI Kit's test support reports not visible in the headless window. The library and `mutation_remote` failures include APFS folding `ſ` into `s` (a branch-name collision) and the `/private/var` symlink giving `RepositoryNotRegistered`; several retirement fault-injection tests need a look one at a time.
- Compiling the tests takes 20 minutes on Windows, 30 on macOS and 8 on Linux before any test runs.

Scope:

- Build: the optional nextest filter input and the Windows and macOS partitions, documented in AGENTS.md's CI section.
- The cause of each failure on Windows, macOS and GitHub's Linux runners found and fixed: a product defect in the product, with a test at the cheapest layer that catches it, on Linux where it can be reproduced there (for example a fixture under `core.autocrlf=true`); a test's own assumption about the host in the test.
- Clippy with `-D warnings` and the desktop release lint clean on Windows and macOS, with code gated to the platforms that use it rather than lints allowed wholesale.
- vh-2cp89's toolchain condition in Build and Regression.

Out of scope: making Windows and macOS runs faster beyond splitting them (Cycle 06); a smaller test set for those platforms (Cycle 05).

Acceptance:

- Build passes with `suite=ci` and with `suite=regression` on all four platforms (`platforms=all`), each split run inside its job timeout. A test that cannot run on a hosted runner says why in code and is gated to the platforms where it can, each with the owner's OK.
- Each fix names its cause in the review-ready comment, with the test that fails without it.
- The folded tickets are closed, vh-nnt39 with a comment that its failures are fixed and its speed part is Cycle 06's.
