---
slug: vh-d5tnf
id: 01MA4SJ1GWF1VFJT4GDQS695W1
title: Four real-sandbox factory tests fail on GitHub's Linux runners
type: defect
status: duplicate
project: manyhands
team: core
closed_at: 2026-12-18T14:53:59Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Duplicate of vh-pb7rv (`01MA4A466ZVXG06QKC5NFM6KQN`), filed from Wave 08 Cycle 02's Build run; this ticket's new evidence (the nextest runs, and aarch64's two further failures) is a comment there. Closed as a duplicate with the owner's go-ahead on 2026-12-18.

Filed from Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) with the owner's go-ahead on 2026-12-18 (Cycle 03 decision 16), from its GitHub evidence runs on `775733e8`: Regression https://github.com/vhodges/manyhands/actions/runs/50295744610 and Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50295750329; details in Cycle 03's execution ledger (docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md, "Task 7: the results").

On GitHub's `ubuntu-24.04` runner (x86_64), with `MANYHANDS_REQUIRE_SANDBOX=1`, `factory::host_tests::the_design_checkpoint` and `factory::stage_tests::launch_hands_bubblewrap_its_descriptors` fail under nextest (both Linux x86_64 jobs) and failed the same way under `cargo test` in Cycle 02's Build run 50184697828. On `ubuntu-24.04-arm` two more fail as well: `factory::check_tests::a_weakened_sandbox_shows_its_hazards` (`src/factory/check_tests.rs:347`, `left == right`) and `factory::host_tests::nothing_outlives_a_run` (`src/factory/host_tests.rs:2540`). They pass on the owner's machine.

`the_design_checkpoint` (`src/factory/host_tests.rs:4607`, "experiments failed"): `F-15 3 resolv.conf through links: a bind onto a link: ExitStatus(unix_wait_status(256)): No routable interface for IPv6: IPv6 is disabled`. `launch_hands_bubblewrap_its_descriptors` (`src/factory/stage_tests.rs:1237`): `ip` inherited descriptors `0 1 10 11 142 145 2`, more than the test allows (the runner's process holds descriptors the test does not expect).

Expected: each either passes on GitHub's runners or skips there with a stated reason (an environment the sandbox cannot use, such as a host without IPv6), so the nightly Regression run is green for the right reasons.