---
id: 01MAVZCR5Y3ZR7K3FFWQY9STA3
item_id: 01MAVX40TPJMJYN3J92FJ365G7
created_at: 2026-12-27T14:45:24.61749055Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...HEAD through 06c355d44, the ticket's acceptance, and Hamilton's evidence. The implementation is test-only: both busy action lists match offering_holder; the golden normalizes the actual holder ID; UnlockFailed matches the intended transport change; both added tables exist; and seeding request_prune_state before both registry snapshots preserves the no-prune comparison rather than excluding the table. The cli_remote golden is untouched. No code correctness finding.

Important — verification is incomplete. tests/fixtures/mutation_v1/poll_once_busy.json changed, so AGENTS.md's fixtures row requires cli, mutation_contract and read_contract. The review-ready evidence records none of these. Run these required targets through Devenv with MANYHANDS_REQUIRE_SANDBOX=0 and --all-features --locked, and record their results. Also record the five exact-name runs requested by the ticket (the current evidence only lists their broader target/module runs). Do not rerun already-green broader checks on the unchanged tree. Name any actual sandbox skips, rather than only saying that sandbox_or_skip tests skip.

Reviewer checks: git diff main...HEAD --check passed. I reran only the doubtful failure: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test repository_enablement publication_selection_rejects_a_symlink_configuration_file_without_mutation -- --exact. It failed deterministically with Io versus DirtyConfigurationPath (0 passed, 1 failed, 0 ignored). This is not established as a sandbox effect: the ticket explicitly excludes the sixth nightly failure as vh-zm5qc, and vh-23txt identifies it as the symlinked-configuration internal_error regression. The product path and this test are unchanged by this branch, so this known failure does not itself block this narrowly scoped test repair. No other Cargo tests were rerun by the reviewer.

Next: implementer supplies the missing required verification and exact-name evidence, then re-review. Status: changes_requested for the verification gap only. CI remains for the person setting merge_approved to check after publication.

— reviewer, Dijkstra