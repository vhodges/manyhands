---
id: 01MBBEP07Y7QHD6JZZAKG7KG2G
item_id: 01MBB9997FHEN0295BMZWCVKJ2
created_at: 2027-01-02T15:00:59.773860159Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checked and ready to close, 2027-01-02. The fix is 7e86b45c4 on this branch, which holds main 2231f94f1.

- (1) `src/factory/harness.rs`: `RateLimit::limited`'s expectation now reads `all(not(target_os = "linux"), not(test))`, as its `impl` block's does.
- (2) `src/repository/mutation/bind/factory_close_tests.rs`: on Windows the test links `clones/hub` with `std::os::windows::fs::symlink_dir`, and `std::os::unix::fs::symlink` is used only on Unix. No platform gate was needed. The test is not in Windows' smaller regression set, so no Windows run has exercised it yet; a filtered Windows Build run would.
- (3) `tests/mutation_replay/reenter.rs`: `data_of` is `#[cfg(unix)]`, as its callers are.

Local, through Devenv on Linux x86_64 (not in a factory worker, so the real-sandbox tests ran), all passed: `cargo fmt --check`, the toolchain and no-GPUI checks, `cargo check --all-features`, clippy `--all-targets --all-features -D warnings`, `cargo test --test e2e` (5); and with `--all-features` the changed test by exact name (1), `--lib factory` (276, 1 ignored), `--test cli factory::` (43), `--lib repository::mutation` (240), `mutation_confirmation` (194), `mutation_contract` (54) and `mutation_replay` (440).

GitHub: CI on the branch (run 53303870167) passed. Build `suite=ci` run 53303901546 passed on Linux x86_64 and aarch64 and on Windows, Windows' Lint included; macOS got no runner there, and Build `suite=ci` run 53311607465 on macOS alone then passed, its Lint included. Build `suite=regression` run 53303904121 built the test targets on every platform. macOS slices 1/4 and 4/4 passed there and 2/4 and 3/4 got no runner. Its failures are outside this change: Linux and Windows flakes, recorded on vh-j01tj, and four Windows failures, filed as vh-hc0bp (`01MBBDBRRKFS9EQ2Z6012T0V97`).

The owner's decision (2027-01-02): close it as done once green, after the macOS check.