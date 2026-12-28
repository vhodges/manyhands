---
id: 01MAQ34B0YGNGA5A1W50VZBMNR
item_id: 01M5E7EPQ11P487GBG2Q9MTVF6
created_at: 2026-12-25T17:14:14.95619035Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. A registration-only preview (an enabled repository not yet registered here) now has `identity: null` and succeeds with no Git identity. A preview that writes configuration or commits is unchanged and still answers `identity_required`.

Changes:
- `RepositoryPreviewDto.identity` is `Option`. `RepoBinding::preview` handles the registration-only case before the identity lookup.
- `schemas/v1/preview.schema.json`: `identity` may be null.
- New fixture `repo_enable_registration_preview.json`. `repo_enable_preview.json` and `repo_create_preview.json` are unchanged.
- The desktop confirmation (`confirm.rs`) and the CLI human output omit the identity rows when there is none.
- Tests:
  - `mutation_confirmation::a_registration_with_no_git_identity_previews_registers_and_replays` (isolated Git home, no identity: preview writes nothing, execute registers, replay answers the same).
  - `desktop::view::confirm_tests::a_registration_without_an_identity_shows_no_identity_rows`.
  - A golden test in `mutation_contract`.
  - A human-output assertion.
  - Existing tests adjusted for the nullable field.
  - `repo_enable_with_no_identity_at_all_is_identity_required` still passes.

Evidence (`MANYHANDS_REQUIRE_SANDBOX=0`; sandbox tests skipped):
- Static gates: fmt, clippy `--all-targets --all-features -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: clean.
- `--test e2e` (no all-features): 5 passed.
- `--lib repository::mutation`: 227 passed.
- `--bin manyhands-cli`: 414 passed.
- `--bin manyhands desktop::view::confirm`: 11 passed.
- `--test mutation_confirmation`: 193 passed.
- `--test mutation_contract`: 54 passed.
- `--test mutation_replay`: 433 passed.
- `--test read_contract`: 75 passed.
- `--test cli`: 557 passed, after fixing `enable_an_enabled_but_unregistered_repository_registers_it`, which asserted the old identity.
- Not run: `mutation_remote`/`cli_remote`, because the change reaches no remote path. The desktop release lint was not run separately. Clippy `--all-features` covered the desktop code.

Next: review.

— implementer, Hamilton