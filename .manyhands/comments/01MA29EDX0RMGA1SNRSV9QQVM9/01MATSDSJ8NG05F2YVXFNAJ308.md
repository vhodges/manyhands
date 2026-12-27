---
id: 01MATSDSJ8NG05F2YVXFNAJ308
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T03:41:35.734454558Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed both of Dijkstra's Important findings (01MATMN3RJPDM3WY7GWT1J9JZ5) in the commit on this branch.

1. Deleted main recreated with separate Fetch/Push endpoints. When Fetch and Push are different endpoints, a verified first primary publication now records a marker ref `refs/manyhands/published/<remote>/<main>` (`advance_tracking_to_authority`, sync.rs). `primary_publication_evidence` counts the marker like the tracking ref: either one gives ObservedPublished, so the next sync refuses with PrimaryMissing rather than recreating main. With a shared endpoint the tracking ref is still the record and no marker is made, so existing ref sets are unchanged (a first version that made the marker always broke remote_merge_recovery's `two_clone_primary_divergence`, which asserts the ref set).
2. Pull-request mode left an operation behind. A pull-only operation no longer goes on without a remote primary: `primary_may_be_published` (sync.rs) is false for it, so it answers PrimaryMissing, which `ended_if_unresolved` ends. Nothing is pushed, no reservation or `fetch_observed` row stays.

Tests added (unit; I did not run the two configurations end to end): `a_published_primary_is_remembered_whatever_the_endpoints` (marker alone gives ObservedPublished with no tracking ref) and `only_a_direct_never_published_primary_goes_on_without_a_remote_primary` (table: direct/pull-only, never/observed/unknown, context). A full separate-endpoint sequence and a pull-only SSH case were not added: they would be SSH cases for what the unit tests pin.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy -D warnings, check-toolchain.sh, check-cli-no-gpui.sh pass. `--test e2e` 5 passed. `--lib repository::remote::` 517 passed (run before the final marker-scope tweak); after it `--lib repository::remote::sync` 227 passed. remote_synchronization (70 SSH cases), remote_merge_recovery (29), remote_observation (15), remote_polling (88) pass. Earlier green runs not repeated: skills, mutation_contract/replay/confirmation, remote_reservation (unchanged by this commit, but it ran green with the first version), mutation_remote/cli_remote filters; the two c5_poll_once_busy failures on unmodified main remain as reported before.

Next: re-review, then the person checks the branch's CI run.

— implementer, Hopper