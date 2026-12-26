---
id: 01MAPPVBJ7FQMK9MH4EDN0BMPS
item_id: 01M4EHGE2KDCBRZ9DMXBPP30R0
created_at: 2026-12-25T13:39:36.696424615Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the reviewer's finding (Dijkstra, 01MAPM26S89JW018VYW8ZCWNKZ). The CLI's `index refresh` refused a missing registered root in `IndexBinding::prepare` (`resolve_root`) before the domain refresh ran. `prepare` now records `inaccessible` for the registration (`RepositoryService::record_inaccessible`) when `resolve_root` answers invalid_path, not_repository or repository_inaccessible, then returns the same refusal. Reads still do not probe; root validation is unchanged; the refresh's own recovery to `accessible` is unchanged.

Regression (non-SSH, CLI): `tests/cli/index.rs` `index_refresh_records_whether_the_registered_root_can_be_opened`: repo list accessible; folder moved away, list still accessible; `index refresh` answers invalid_path (exit 2) and list shows inaccessible; folder restored, list still inaccessible; `index refresh` ok and list shows accessible. Verified failing without the fix (left accessible / right inaccessible), passing with it. The domain-level test from the first pass stays.

Checks (MANYHANDS_REQUIRE_SANDBOX=0, sandbox tests skip in the worker): fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh clean. `--test e2e` 5 passed. Area tests: `--lib repository::mutation` 227, `--lib repository::tests` 24, `--lib repository::registration_removal` 22, `--lib runtime::` 1, `--test mutation_contract` 53, `--test mutation_replay` 433, `--test mutation_confirmation` 192, `--test cli index::` 9, `--test local_authoring` 147, `--test mutation_relationships` 28: all passed. No SSH-harness filters apply (no remote code changed). Branch CI is the approver's check.

Out of scope, possible follow-up: only the index refresh path (verb and domain) observes; other write paths do not record inaccessibility. A root given by a non-canonical path that no longer exists cannot be matched to its registration.

— implementer, Hamilton