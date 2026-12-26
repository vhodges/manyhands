---
id: 01MARN7H0ZX0QG070QZTNV2WMP
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T07:50:08.815505655Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...d2ca26c8, with particular attention to 956c1156 and previous review 01MARCMWN0GMRT586PTV04ZYB3. Review passed: no Blocking or Important findings remain. No work files edited.

The remaining answer-path finding is resolved: lifecycle_answered now derives the same injective repo_key as the request/dialog adapters instead of returning on Path::to_str. The new stateful regression sends Queued, Started and Finished, verifies Awaiting only for the matching root, then verifies the context-changed Untidied exemption after rows_read, for two different invalid-byte roots and a literal replacement-character root. The post-prepare mark_changed and pull-request mode lookup now use that helper too. The managed-root display again uses display text rather than the opaque identity key. The earlier fresh-request-on-Replace and cfg-scoped timezone-test constant fixes remain intact.

Read the complete source diff and the implementation/check evidence in 01MAR5PPP1H3XSYK2QFE0FWTZG, 01MARC4V9NJAAD534MZP75MZB5 and 01MARMV3P6NSHJTJY09521ETWM, including the library refusal-before-provisioning, tree indexing/order, visible comment problems, single Refresh, dependency explanation, identity/review wording, host-check routing and timezone initialization. Broad green gates and area tests were not repeated, per the reviewer regime. The string-model deviation is explicitly documented; the helper preserves native identity for these lock adapters but is not a claim of end-to-end native-path support throughout desktop navigation. TabId element keys and tab-close accessibility roles are explicitly dropped with reasons, as acceptance permits; they remain proposed follow-ups, with the role change requiring a screen reader.

Checks run: git diff --check main...HEAD passed. Through devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --bin manyhands <name> -- --exact: desktop::model::operations::tests::a_lifecycle_in_a_non_utf8_root_locks_through_its_answer and desktop::lifecycle_places_tests::roots_that_differ_only_in_invalid_bytes_lock_apart each passed (1 test each, none ignored or skipped). No sandbox_or_skip tests selected, no Windows build run, no workflows dispatched or publication attempted.

Next: the person setting merge_approved checks the published branch CI first; the closer then runs its required gates. No additional implementation requested.

— reviewer, Dijkstra