---
slug: vh-hwf8k
id: 01MBB9997FHEN0295BMZWCVKJ2
title: 'Windows and macOS: three test-code compile errors since vh-ra8h5, vh-2twr9 and vh-n8e0g'
type: defect
status: done
closed_at: 2027-01-02T15:01:49Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
The pre-release Build runs of 2027-01-02 on main 2231f94f1 (`suite=ci` run 53295743786, `suite=regression` run 53295746779, both `platforms=all`) were red on Windows and macOS with three compile errors, all in test code or under clippy only. Linux x86_64 and aarch64 passed both. Nothing had built Windows or macOS since Wave 08 Cycle 06's Build runs of 2026-12-21, and the nightly is Linux only. The release binaries are not affected. macOS regression slices 2/4 and 3/4 never got a runner (GitHub's macOS capacity), and 1/4 and 4/4 passed.

Filed with the owner's go-ahead on 2027-01-02 and worked in the owner's session, before 0.4.0 is tagged. It is in no queue.

## The errors

1. macOS, clippy (`cargo clippy --all-targets`, the lib test): `src/factory/harness.rs:282`, "this lint expectation is unfulfilled". `RateLimit::limited` carries `#[cfg_attr(not(target_os = "linux"), expect(dead_code, ...))]`, and since 7dd304ae6 (vh-ra8h5, 2026-12-28) `src/factory/harness_tests.rs:524` calls it in a test that every platform compiles. The `impl` block's own expectation already reads `all(not(target_os = "linux"), not(test))`; the method's needs the same.
2. Windows, the lib test (clippy and the test build): `src/repository/mutation/bind/factory_close_tests.rs:1266` calls `std::os::unix::fs::symlink` (E0433) in `a_stored_published_cleanup_is_abandoned_through_the_factory_command`, from 7e5f24948 (vh-2twr9, 2026-12-29). The test links the factory directory's `clones/hub` to the scene's clone. `factory.toml`'s `path` key would avoid the link, but it accepts only a path that starts with `/` (`valid_sandbox_path`, `src/factory/config.rs`).
3. Windows, clippy (`tests/mutation_replay`): `tests/mutation_replay/reenter.rs:1254`, `data_of` is never used, since its only callers are `#[cfg(unix)]` tests. From b8699ca28 (vh-n8e0g, 2026-12-30).

## Expected

- (1) The method's expectation reads `all(not(target_os = "linux"), not(test))`, as its `impl` block's does.
- (2) Owner decision (2027-01-02): portable first. On Windows the test links the folder with `std::os::windows::fs::symlink_dir`. Only if that cannot work on GitHub's Windows runners is the test limited to Unix, with its reason beside it, and a comment here says so.
- (3) `data_of` is `#[cfg(unix)]`, as its callers are.

## Tests

Local: the local CI tier and the area's own tests of the three paths (`--lib factory` and `--test cli factory::`; `--lib repository::mutation` with `mutation_contract`, `mutation_replay` and `mutation_confirmation`, which also covers `tests/mutation_replay/`). Windows and macOS: Build on the ticket's branch with `suite=ci` and `suite=regression`, `platforms=all`, which also gives 0.4.0 its Windows and macOS test results.