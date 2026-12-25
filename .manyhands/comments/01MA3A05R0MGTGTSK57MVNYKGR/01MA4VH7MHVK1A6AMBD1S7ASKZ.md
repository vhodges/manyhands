---
id: 01MA4VH7MHVK1A6AMBD1S7ASKZ
item_id: 01MA3A05R0MGTGTSK57MVNYKGR
created_at: 2026-12-18T15:15:14.100427657Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Fixed by Wave 08 Cycle 03 (vh-necew), merged to main at `95cdf242` on 2026-12-18 (fix commit `1e70e953`, Cycle 03 decision 14, named edit E-2).

Evidence: Build (regression, all) https://github.com/vhodges/manyhands/actions/runs/50295750329, job `x86_64-pc-windows-msvc`, on `775733e8`: `cargo nextest run --profile regression --all-features --locked --no-fail-fast --target x86_64-pc-windows-msvc` compiled every test target, the desktop binary's tests included (build finished 12:51:55Z), and ran 1,749 tests before the owner had the run cancelled. Linux is unchanged (the static gates, the desktop release lint, and the desktop binary's 2,111 tests passing locally under nextest).

Windows' test failures (237 in those 1,749) and its run time are vh-nnt39; Windows clippy, including unused imports left by Unix-only tests, is vh-g2tw6.