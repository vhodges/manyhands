---
id: 01MB98GXXCXE22PX87DS35K4WY
item_id: 01MAD3PR8MYC347ZYRS4FVWVT0
created_at: 2027-01-01T18:34:53.018803851Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
The nightly Regression run of 2027-01-01 (run 53147128426, job 164577802354, main at 2231f94f1; the nightly is one Linux x86_64 job, not Build's slices) failed one test of 9,230, in a way this ticket has not recorded: `factory::host_tests::the_design_checkpoint` failed in 0.036 s at the real-sandbox gate, before any of its own rows ran. It panicked at `src/factory/sandbox_support.rs:49`: "the sandbox cannot start, and MANYHANDS_REQUIRE_SANDBOX is 1: the pack-shaped sandbox ended with status 137 (no output)".

Status 137 is 128 plus SIGKILL (`status_code`, `src/factory/host.rs`): the first sandbox of the gate's start check (`sandbox_starts`, `host.rs:2139`), the Pack-shaped one, was killed and wrote nothing. Under nextest each test is its own process, so each sandbox test runs its own start check.

The test passed on the three nights before, and the sandbox tests beside it passed their own gates in this run: `nothing_outlives_a_run` ended about 0.04 s before it started, `a_run_and_its_stages` ran around it (14:03:46 to 14:04:44 UTC), and `the_home_is_rebuilt` started just after it. The test's failure listed above (`host_tests.rs:4646`) was in its own rows, not at the gate.

One row beside it SIGKILLs a pack process from outside: `a_run_and_its_stages`'s `pack_is_the_workers_fault` with "a signal from outside" (`src/factory/host_tests.rs:1007`). It picks only a child of its own test process (`outermost_pack_process`, `host_tests.rs:592`), so it should not reach another test's sandbox, and the log does not say whether that row ran at that moment. The host signals a stage's group only before it reaps the group's first process (`poll_stage`, `host.rs:673`; `Drop for Stage`, `host.rs:768`). The cause is not known.

The owner chose to wait for the next nightly (2027-01-02) before acting on it. If it recurs, it is added here; a retry entry still needs the owner's OK.