---
id: 01MA582W8GHXBQS3TTV3VW636N
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-18T18:54:34.529022964Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint 1, 2026-12-18: the inventory run, Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50331970003 on `f3944d5a`.

macOS (3 jobs, all finished): 75 failures, 23 + 25 + 27. They are Cycle 02's 73 (vh-8wpw1) and two more drafts tests, `desktop::view::item::edit_tests::done::a_drafts_page_discard_ends_the_kept_session_and_says_so` and `::done_after_typing_and_undoing_discards_the_stored_draft`; none of Cycle 02's passed. Test time per job 72, 53 and 54 min; jobs took 66 to 122 min with the compile. The split fits.

Linux aarch64 (finished): 3 failures in 9,010, 127 min of tests: vh-pb7rv's `factory::host_tests::the_design_checkpoint` and `factory::stage_tests::launch_hands_bubblewrap_its_descriptors`, and vh-ve2se's `desktop::view::lifecycle::confirm_tests::enter_confirms_esc_cancels_and_focus_returns`.

Linux x86_64: cut off by its 165-minute timeout at test 8,016 of 9,010. Every test ran about 1.83 times slower than in Cycle 03's Regression run 50295744610 (median over 6,601 tests, the same in every binary, on the same image version 20261129.29.1), so the runner was slower, not the suite. Failures so far: vh-pb7rv's two, and `a_drafts_page_discard_ends_the_kept_session_and_says_so`, which also fails on macOS. Consequences: Cycle 05's warning budget cannot assume GitHub's times vary by about 20%, and the nightly's 165-minute timeout does not survive such a runner.

Windows: all six jobs failed to compile, my fault. `f3944d5a` ran the test step under `shell: bash`, which on Windows is Git's bash; its MSYS Perl came first on the path and could not configure the vendored OpenSSL build ("Can't locate Locale/Maketext/Simple.pm"), which `build.yml`'s comment on the SSH helpers already warned of. Fixed in `012670a4`: the step runs under PowerShell on every platform, as the helper step does; its argument list checked locally with PowerShell 7.6 and a stand-in `cargo` (a filter holding spaces and quotes arrives as one argument; success exits 0, failure non-zero). actionlint clean; CI green: https://github.com/vhodges/manyhands/actions/runs/50363779801.

Dispatched with the owner's approval: Build (regression, Windows) https://github.com/vhodges/manyhands/actions/runs/50365398322 on `012670a4`, 6 jobs.

Research on the known failures (read-only, 2026-12-18), for the plan: Windows' 145 `ExternalChange` failures come from `git_image`'s raw comparison of libgit2's `C:/…` worktree path with the stored verbatim `\\?\C:\…` path (`src/repository/local_sync/observe.rs:127-138`), confirmed by `observe_tests::git_change_between_sessions_is_external_change`, whose second read is never reached; this corrects checkpoint 0. macOS: raw `/var/…` against canonical `/private/var/…` in many fixtures and in two library comparisons (`src/repository/context_retirement/preserve.rs:225`, `src/repository/mutation/request_scope.rs:117`, unverified); a long repository path that pushes Settings' Manage button out of view (39 desktop failures); `ctrl-enter` where the save key is `secondary-enter`, `cmd` on macOS (3); and single causes (APFS folding `ſ`, Darwin's `PENDIN` bit, a socket path over 104 bytes, a macOS branch that skips its setup).