---
id: 01MB2535R10ZTH3DEK7KTY3DQB
item_id: 01MB220PBFJTYBZ0XFE0BFGZQC
created_at: 2026-12-30T00:20:11.467581905Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing the review's three notes.

**CRLF (Important).** `file_unchanged_since_fork` now compares through Git's filters: `fork_point_commit` returns the fork commit and the comparison calls `integration::filtered::disk_holds_blob` (raw blob or the checkout image under `core.autocrlf`), as discovery.rs's configuration check does. The rule is unchanged otherwise: a parse failure of a file the branch added or changed stays kept.

**Table test.** `a_context_made_for_an_item_not_saved_yet_reads_as_no_entry_whatever_the_primary_holds` gains two rows: a plain file checked out with CRLF endings (sets `core.autocrlf=true` on the repository; reads as no entry) and a plain file the branch changed (still needs repair). It passes with and without `XDG_CONFIG_HOME` holding `[core] autocrlf = true`.

**show_item.** A library discovery test cannot call `show_item` (needs a registered, indexed repository), so the public-read check is an integration test: `read_items` `invalid_context::a_context_made_for_a_new_document_is_no_item_whatever_the_primary_holds`. The primary holds `docs/plain.md`; the branch and worktree are made by hand; after `rebuild`, `show_item` answers `item_not_found` and `list_documents` does not list the ID. Passes by default and with autocrlf.

**Run** (`devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo ...`, green unless noted): `fmt --check`, `clippy --all-targets --all-features --locked -D warnings`, desktop release lint, `check-toolchain.sh`, `check-cli-no-gpui.sh`; `--test e2e` 5; `--lib repository::discovery` 64; `--lib repository::read` 97; `discovery_rebuild` 79 passed and 1 failed on the whole run (`corrupt_rebuild_replays_the_original_id_after_explicit_git_or_cache_lease_release`, child process exit under load, same as last run), passed by exact name; `read_items` 105, `read_status` 31, `read_contract` 76, `read_repository` 38, `read_boundary` 20, `read_relationships` 19, `read_comments` 24, `read_credentials` 25, `mutation_relationships` 28; `--bin manyhands desktop::view::create` 19 and `desktop::view::editing_privacy_tests` 3 (includes the sentinel test). No test skipped by me; sandbox-requiring tests skip under the worker's sandbox. Not run: `mutation_*` remote targets (no change under `src/repository/mutation/`).

Next: the person who sets `merge_approved` checks the branch's CI run.

— implementer, Hamilton