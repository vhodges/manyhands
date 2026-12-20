---
slug: vh-g2tw6
id: 01MA39ZJNB71MGK87Q2Z5TW7ZC
title: 'Clippy fails on Windows: Windows-only dead code and lints'
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-20T13:25:50Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 08 Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`), which made Build a dispatched four-platform workflow; filed with the owner's go-ahead on 2026-12-17. Build (ci, all) run https://github.com/vhodges/manyhands/actions/runs/50184686463, job `x86_64-pc-windows-msvc`, on `93b96de4`. That Cycle's decision 14 expected ten `dead_code` warnings in `src/repository/transport/agent.rs`; under clippy with `-D warnings` there are more.

`cargo clippy --all-targets --all-features --locked --target x86_64-pc-windows-msvc -- -D warnings` fails. The library, 13 errors: dead code in `src/repository/transport/agent.rs` (`MAX_MESSAGE` :15, `MAX_KEY_FILE` :17, `REQUEST_IDENTITIES`, `IDENTITIES_ANSWER`, `SIGN_REQUEST`, `SIGN_RESPONSE` :23-26, six never-constructed variants :37, `key_algorithm` :189, `put_string` :194, `take_string` :199); unused imports `std::collections::BTreeMap` and `NOTICE_ENVIRONMENT` in `src/factory/notice_tests.rs:1` and `:5`; `large_enum_variant` at `src/repository/basis.rs:186`; two `while_let_loop` at `src/repository/discovery.rs:2357` and `:2476`.

The library's tests, 29 errors in all, adding: `unused_mut` at `src/repository/basis.rs:1148` and `src/repository/definition_write_tests.rs:771`; dead code at `src/factory/dispatcher.rs:1465` (`with_sender`, `pending_stop`), `src/factory/sandbox.rs:53` (`find_on`), `:214` (`Prepare`), `:419` (`File`, `Folder`, `Variable`), `src/factory/notice_tests.rs:20`, `:30`, `:42` and `src/factory/table_tests.rs:6`, `:9`, `:58`; `set_readonly(false)` at `src/repository/native_resolution/windows_tests.rs:359` and `:447`.

The desktop release lint, `cargo clippy --locked --target x86_64-pc-windows-msvc --features desktop --bin manyhands -- -D warnings`, fails on the same 13 library errors.

Expected: both commands pass on Windows, with code gated to the platforms that use it rather than the lints allowed wholesale. Check with Build `suite=ci`, `platforms=x86_64-pc-windows-msvc` (each dispatch needs the owner's approval). The macOS errors are a ticket of their own.