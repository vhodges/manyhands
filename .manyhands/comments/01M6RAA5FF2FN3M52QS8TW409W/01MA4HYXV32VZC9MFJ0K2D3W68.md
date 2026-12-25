---
id: 01MA4HYXV32VZC9MFJ0K2D3W68
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T12:27:56.252910299Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 5 and 6, 2026-12-18.

Task 5 (AGENTS.md, K-4, K-5), commit `ec9fa38b`: design Part F. The regression suite is now `cargo nextest run --profile regression --all-features --locked --no-fail-fast`, then `cargo test --doc --all-features --locked`, nightly and through Build, never for a ticket; everyday and review-ready commands stay `cargo test`. Added: the slowest-tests command with its JUnit artifact, the rules for retried flakes (ticket and the owner's OK) and run-alone cases (with the line protected), and an area-table row for .config/nextest.toml. The CI section's Regression and Build lines point at that definition. The sentence on Windows' 360-minute limit waits for Task 7.

Task 6 (the workflows, K-4), commit `47dd5bc4`: regression.yml and Build's regression suite install cargo-nextest 0.9.143 (taiki-e/install-action), run the nextest command (Build with --target), then the doctests, and upload the JUnit file as junit-<target>; the desktop release lint stays last. Build's matrix entries carry regression_timeout (345 until Task 7 measures), read by the job's timeout-minutes. actionlint finds nothing; the matrix script still gives four entries, one, or 'unknown platform'.

This push runs CI on the branch. Next is Task 7, the GitHub evidence runs, which need the owner's approval for each dispatch.