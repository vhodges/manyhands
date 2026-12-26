---
id: 01MAPK69508DX7B31FVXE0J7XX
item_id: 01M4EHGE2KDCBRZ9DMXBPP30R0
created_at: 2026-12-25T12:35:40.077131076Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fix: when `refresh_repository` cannot open a registered root (canonicalize, discover or directory check fails), `RepositoryService::record_inaccessible` (src/repository.rs) stores `accessibility = 'inaccessible'` for that registration, best effort, and the refresh's own error is still the answer. A later refresh that opens the root already stores `accessible` again. Reads still do not probe.

Test first: `repository::registration_removal::tests::a_refresh_records_whether_the_registered_root_can_be_opened` (list shows accessible after the folder is removed, inaccessible after the refresh, accessible again after restore and refresh). It failed before the fix and passes now.

Evidence (run with MANYHANDS_REQUIRE_SANDBOX=0; the sandbox-gated tests skip in the worker): fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh and check-cli-no-gpui.sh all clean; `cargo test --locked --test e2e` 5 passed; `--lib repository::tests` 24 passed; `--lib repository::registration_removal` 22 passed; `--lib runtime::` 1 passed; `--test local_authoring` 147 passed; `--test mutation_relationships` 28 passed. Branch CI is the approver's check after the dispatcher publishes.

Out of scope, possible follow-up: only the refresh path observes; other write paths do not record inaccessibility.

— implementer, Hopper