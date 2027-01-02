---
id: 01MBBTCTVFYKQ9TJ23BRQMM11Q
item_id: 01MAD3PR8MYC347ZYRS4FVWVT0
created_at: 2027-01-02T18:25:38.067051835Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Work done (commit on the ticket branch). Not every flake here has a fix: two are fixed or made diagnosable, the rest need evidence I cannot get inside the factory.

**Fixed: `desktop::services::preempt::tests::preemption_table` ("an Ok did not end it", a cancel seen twice; Windows, twice).** The cause is a race in the test double, `PollingBackend::cancel_poll` (`src/desktop/test_support/polling.rs`). For an effective cancel it released the held poll first and recorded the cancel in `cancels` afterwards. The released poll could end, and the test could read `cancels()`, before the third cancel was recorded, so it saw two. Slow Windows scheduling makes the window visible. `cancel_poll` now records the cancel, then releases the poll. This is a test-support change only.

**Made diagnosable: the Linux sandbox tests in `factory::host_tests`** (`a_run_and_its_stages`, `nothing_outlives_a_run`, `a_rate_limit_ends_the_run`, `the_design_checkpoint`). Their failures are a stage ending `Failed(PrepareFailed)` where the row expected a start, and the message gave no reason. The host writes the reason to the run log (`log.note`). Only `ends_with_logged` printed it, and most rows use `ends_with`. `ends_with` now appends the run log of the thread's latest fixture, so the next failure shows why the stage failed (pasta, bubblewrap, a missing file). I did not guess a fix: the real-sandbox tests skip inside a worker's sandbox, so I cannot reproduce a start failing under concurrency, and the records here do not show the log.

**Not changed, no cause found:**

- `registry_tests::a_call_keeps_its_lock_on_the_registry_across_reads_and_opens` reads `/proc/locks`. The assert already names which read lost the lock, but the failure record does not say which.

- `scheduler::attention_tests::unlock_after_cancelled_prompt` timed out in `locked_pair` waiting for the attention entries. The 180 s wait means a state was never reached, not slowness, and I could not tell which.

- The nightly's status 137 at the sandbox gate (2027-01-02's nightly has not been added here).

- `quality2_f11_does_not_adopt_reclaimed_owner` (Windows).

Retry entries for these need the owner's OK. The log output added above should identify the sandbox ones on the next failure. Please add the next failure's message here.

Checks run (`devenv shell -- ...`, `MANYHANDS_REQUIRE_SANDBOX=0` for tests), all in this tree:

- `cargo check --all-features --locked --tests`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: pass.

- `cargo test --locked --test e2e`: 5 passed.

- `cargo test --all-features --locked --lib factory`: 276 passed, 1 ignored. The sandbox tests (`sandbox_or_skip`) skipped here.

- `--bin manyhands desktop::services::preempt`: 4 passed. This includes `preemption_table`, which passed once and cannot prove a race fix.

- `--bin manyhands desktop::services`, whole module: 328 passed, 8 failed, all in `desktop::services::submissions::tests` (`no end in 10s`, a 10 s wait in `submissions_tests.rs:100`). The same `submissions` tests pass alone (11 passed) and none uses code I changed, so it is load in a whole-module run here. Not investigated further.

To run outside the factory before approval: `cargo test --all-features --locked --lib factory` with the real sandbox (`host_tests`), to see that the log appends on a failure and that nothing else changed; `--bin manyhands desktop::services::preempt` on a Windows run.

— implementer, Hopper