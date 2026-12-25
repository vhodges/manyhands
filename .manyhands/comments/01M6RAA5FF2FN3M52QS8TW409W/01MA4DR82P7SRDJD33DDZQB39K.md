---
id: 01MA4DR82P7SRDJD33DDZQB39K
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T11:14:23.075065076Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 2 (the harness speaks nextest, K-1, E-1), 2026-12-18: commit `9272d041`.

E-1 (runner_options_regression) first, red as expected: `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact` failed at ssh_harness.rs:373 (`--list --format terse` refused). After design Part A, the same command passed.

By hand on the built ssh_transport binary: `--list --format terse` prints 124 `<case>: test` lines and nothing else (exit 0); `--format=terse` the same; with `--ignored` nothing; `--format json` refused (exit 2); `--exact no_such_case` exits 1 with NEXTEST=1 and 0 without it.

`devenv shell -- cargo nextest list --all-features --locked -E 'binary_id(manyhands::ssh_fixture)'` (every test target built first, 2 min 14 s): 35 cases, the same names as Task 0's list, no parse error.

Also committed: vh-648rh's fix (decision 14, named edit E-2), commit `1e70e953`. retire_tests.rs and quit_tests.rs import FolderMode and superuser under cfg(unix), as their tests already are; polling_privacy_tests is mounted only on Unix. Linux is unchanged; Windows is checked by Task 7's Build run.

Static gates on both commits' tree (check, fmt, clippy --all-targets --all-features, toolchain, no-GPUI): pass.

Also filed with the owner's go-ahead (decision 13): vh-ewntb (the six desktop load flakes) and vh-tcnyx (the closure checkpoint flake), both published.