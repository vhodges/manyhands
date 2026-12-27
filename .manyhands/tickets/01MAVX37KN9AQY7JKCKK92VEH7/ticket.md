---
slug: vh-zm5qc
queue: implementation
priority: 5
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-27T15:26:28Z
id: 01MAVX37KN9AQY7JKCKK92VEH7
title: A symlinked repository configuration is refused as an I/O error since vh-9gry9
type: defect
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Since vh-9gry9 (01M4EHGEBHGMJ2B3BKH9NDW5JJ, merged 6506728cc; commit 35537e55d "read the repository configuration through the guarded reader everywhere"), a `.manyhands/config.toml` that is a symlink is refused as a plain I/O error instead of as a dirty configuration path. The nightly Regression run on main b90bf583 (run 52104471690, 2026-12-27) fails `manyhands::repository_enablement publication_selection_rejects_a_symlink_configuration_file_without_mutation` at tests/repository_enablement.rs:2444: expected `RepositoryErrorKind::DirtyConfigurationPath`, got `Io`. Bisected locally: it passes at 9a19b57cb, just before the merge, and fails at 6506728cc.

Cause: `set_publication_remote_recorded` (src/repository.rs) calls `read_configuration_for` before `ensure_configuration_path_clean`. `read_configuration_for` now reads through the guarded `read_configuration_bytes`, which refuses a link. Before, the link was followed, read as valid, and then refused by `ensure_configuration_path_clean` as `DirtyConfigurationPath`.

Effect: it still fails closed and changes nothing, but the answer changes from `worktree_not_clean` to `internal_error` (`repository_error_code` in src/repository/mutation/outcome.rs). That reads as a fault in Manyhands rather than a file the person can fix. Other callers of `read_configuration_for` probably answer `Io` the same way for a link, a file that is not a regular file, or an oversized file.

Wanted:

- The guarded reader's refusal of a link or a file that is not a regular file reaches every caller of `read_configuration_for` as `DirtyConfigurationPath` (`worktree_not_clean`, with guidance that names the file), or the path check runs before the read. Decide what an oversized file should answer and say so.
- vh-9gry9's guard stays: a link is never followed.
- `publication_selection_rejects_a_symlink_configuration_file_without_mutation` passes unchanged.

Tests: that test is the regression test. If other callers change, add one table-driven library unit test of the classification (link, not a regular file, oversized). Run the area's own tests for src/repository.rs (AGENTS.md), and `repository_enablement`, whose omission from that row is why this showed only in the nightly.

Filed with the owner's go-ahead on 2026-12-27, from the nightly's diagnosis. The same run's five stale tests are vh-q7sk2.