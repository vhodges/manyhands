---
slug: vh-pb7rv
id: 01MA4A466ZVXG06QKC5NFM6KQN
title: Two factory real-sandbox tests fail on GitHub's Linux runners
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:28:18Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-18. Build (regression, all) run https://github.com/vhodges/manyhands/actions/runs/50184697828, jobs `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`, on `93b96de4`, with `MANYHANDS_REQUIRE_SANDBOX=1`. Everything else on both runners passed, including every other real-sandbox test (so the runner does start the sandbox) and all 1535 SSH cases.

`factory::host_tests::the_design_checkpoint` panics at `src/factory/host_tests.rs:4607` with two failed experiments. F-15 3, "resolv.conf through links": on the runner `/etc/resolv.conf` leads to systemd-resolved's stub (`/run/systemd/resolve/stub-resolv.conf`), IPv6 is disabled, and bwrap reports "Can't create file at /tmp/.tmp…/links/run-link: No such file or directory" (pasta: "No routable interface for IPv6: IPv6 is disabled", "Couldn't get any nameserver address"). F-15 6, "pasta closes inherited descriptors": a descriptor was "open" both through pasta and directly.

`factory::stage_tests::launch_hands_bubblewrap_its_descriptors` panics at `src/factory/stage_tests.rs:1237`: "`ip` inherited descriptors: 0 1 10 11 142 145 2". 142 and 145 look like descriptors the runner's own process leaves open to its children, which a developer's terminal does not.

Find, for each, whether the test assumes something about the host that a CI runner does not give (a descriptor the test did not open, a resolver layout) or whether the factory's sandbox really leaks a descriptor or mishandles that resolver layout, and fix that one. Expected: both pass on the Linux runners with the sandbox required. Check with Build `suite=regression`, `platforms=x86_64-unknown-linux-gnu` (the owner approves each dispatch), or wait for the nightly Regression run on main.