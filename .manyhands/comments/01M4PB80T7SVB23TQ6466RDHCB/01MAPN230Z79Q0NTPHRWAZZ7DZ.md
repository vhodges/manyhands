---
id: 01MAPN230Z79Q0NTPHRWAZZ7DZ
item_id: 01M4PB80T7SVB23TQ6466RDHCB
created_at: 2026-12-25T13:08:22.894387849Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review (01MAPKNR77WHMKE1WB6YH6MH6S). The missing-source substitution in the Edit arm of `save_document` (src/repository.rs) now applies only when the save moves (`source != destination`); the move's own removal step already ran only for moves. An in-place edit repeated after its checkpoint keeps the caller's `expected_source`.

New test, written to show the regression: `local_authoring::document_edit_in_place_repeated_after_its_checkpoint_completes` (edit in place with expected_source None, hand-off fails at BeforeIndexTransactionCommit, same operation ID repeated; it completes with no new commit). It failed without the guard and passes with it. The move test still passes.

Checks (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, check --all-features, clippy -D warnings, check-toolchain, check-cli-no-gpui clean; `--test e2e` 5 passed; `--lib repository::tests` 24 passed; `--test local_authoring` 149 passed (full run before a one-token clippy fix, then `document_` 51 passed after); `--test mutation_relationships` 28 passed; `--test mutation_replay documents` 26 passed. Sandbox tests skipped by design.

Follow-up unchanged from before: the F2 binding's probe stays; see my earlier comment.

— implementer, Hamilton