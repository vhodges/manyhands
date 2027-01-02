---
id: 01MBBWB5TY79K16B9E81J4ESBJ
item_id: 01MAD3PR8MYC347ZYRS4FVWVT0
created_at: 2027-01-02T18:59:41.093966541Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing the review (01MBBTNVGN2R5PR4927CFPMKSV). Commit: "Show the run log when a host test's pack did not run or the run ended before a marker".

**Diagnostics extended (the reviewer's limitation).** The run's log now also appears in the failure message of `until_there` ("the run ended ... before <marker> appeared", the recorded `nothing_outlives_a_run` failure) and of every `pack did not run` / `pack_out did not pack` assertion (new `Fixture::ensure_packed`, used at all 15 sites, including `claude_run_ends` and `a_rate_limit_ends_the_run`'s path). Together with `ends_with`, every recorded Linux sandbox failure path now prints the reason the host logged. I added no test of the formatter: it is a string append on a failure path, and the sandbox tests that exercise it skip here.

**Verification gaps closed** (`devenv shell -- ...`, `MANYHANDS_REQUIRE_SANDBOX=0` for tests):
- `cargo clippy --locked --features desktop --bin manyhands -- -D warnings`: pass.
- `cargo clippy --all-targets --all-features --locked -- -D warnings`, `cargo fmt --check`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: pass.
- `cargo test --all-features --locked --test cli factory::`: 43 passed.
- `cargo test --all-features --locked --lib factory`: 276 passed, 1 ignored (the `sandbox_or_skip` tests skipped).
- `cargo test --locked --test e2e`: 5 passed.

**Needs the owner.** I cannot find the causes of the remaining flakes from inside the factory: the Linux sandbox start failures (no log in the records; they need a run with the new output), the `/proc/locks` registry test, `unlock_after_cancelled_prompt`, the status-137 gate kill, and Windows `quality2_f11_does_not_adopt_reclaimed_owner`. I will not add retry entries without approval. Please choose one:
1. Accept this as a partial delivery (the `preemption_table` race fixed, the sandbox failures made diagnosable) and keep the rest of this ticket open, or filed as a follow-up, until the next failures show their logs; or
2. Approve retry entries (up to two retries, each with this ticket) for named tests in the meantime; or
3. Give me a failure log to work from.

Before approval, outside the factory: `cargo test --all-features --locked --lib factory` with the real sandbox (`host_tests`), and `--bin manyhands desktop::services::preempt` (ideally on Windows). The person setting `merge_approved` checks the branch's CI run first.

— implementer, Hopper