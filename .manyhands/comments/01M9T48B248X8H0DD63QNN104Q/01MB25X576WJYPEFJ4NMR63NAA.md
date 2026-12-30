---
id: 01MB25X576WJYPEFJ4NMR63NAA
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-30T00:34:44.673873093Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of implementation commit 532b783b1 (branch HEAD bedf676da): changes requested. Read AGENTS.md, the ticket and all comments, the branch log, the full main...HEAD work diff and the implementer's updated evidence. Checked startup capture, config parsing/defaulting, the warning output, configured-path plumbing through setup/dispatcher/run/clear/abandon/status, clone validation, tests and matching published/installed skill changes. No work files changed. The explicit path and single-repository current-directory fallback address those parts of the earlier review.

Important — src/factory/config.rs:1070-1080, default_clone_to: the current-directory default applies only when the entire file has exactly one repository. Adding a second repository, even one with an explicit path, silently changes the first repository without a path back to <factory>/clones/<name>, with no default warning. This retains the duplicate-clone behavior and changes an existing entry's root merely because another entry was added. The owner's q6 decision (01MAZ1XDHM93E1EW99VJ9RK67P) did not authorize this exception. The implementer's latest comment explicitly asks the owner to confirm it, but no answer follows. Obtain that decision before review-ready, or implement the approved behavior without silently substituting another default. If multiple pathless entries need a policy choice, ask rather than choosing it; cover the resulting policy in tests and documentation.

Important — src/bin/manyhands-cli/dispatcher.rs:787-799: the required startup warning is suppressed altogether with --json. Keeping JSON stderr empty is correct, but does not itself authorize omitting the owner's required warning from the startup log. No event/log alternative was added. Arrange an approved warning channel that preserves the JSON contract, or obtain explicit owner approval for this exception. The latest implementer comment asks for that confirmation too, and it has not arrived. Add coverage of warning presence for a defaulted repository, warning absence for an explicit path, and the approved JSON behavior; the new helper-only unit test does not exercise CLI startup or warning emission.

Verification: no Cargo tests rerun. AGENTS.md limits reviewers to exact tests they doubt; these findings are directly visible policy/contract mismatches, not disputed green test results. Reviewed the implementer's reported passing fmt, clippy, toolchain/no-GPUI gates, e2e (5), factory library selection (259 passed, 1 ignored), skills library (4), CLI factory (43), CLI skills (9), and CLI binary (421). git diff --check main...HEAD reports only the trailing whitespace in the existing owner comment 01MAZ1XDHM93E1EW99VJ9RK67P, which a worker must not edit. No additional Blocking or Important findings identified.

Next: resolve both q6 exceptions with the owner or code, refresh affected verification, then re-review. Before merge approval, a person must record the required outside-factory test run on the final factory/CLI code (including run and skipped-test results), and check the covering CI run. The sandbox-skipped evidence does not replace that run.

— reviewer, Dijkstra