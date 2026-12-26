---
id: 01MARC83PFXXA1DD7EPB80Y690
item_id: 01M70CF14M3YC6SR8T9JJ6XQBG
created_at: 2026-12-26T05:12:55.135051706Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's R3 (comment 01MAR9V0G90J7JWATF1RCSA1TE) in commit "fix: scope a local unlock's selection to its own registry".

Fix: unlock_generated_key no longer records its selection under the shared empty-path sentinel. It uses the service's own registry_path as the selection scope (keys/inspection.rs), including the no-selection and failure branches, so two registries sharing a session no longer treat each other's unlock as a selection change. A selection change within one registry still forgets the previous key.

Test: tests/key_material.rs independent_registries_sharing_a_session_do_not_evict_each_other: unlock A, B, A in separate registries, provider called twice; then B's registry clears its selection and A stays cached. The existing a_local_selection_change_forgets_the_previous_key_only still passes.

Checks (MANYHANDS_REQUIRE_SANDBOX=0; no sandbox test named as skipped): fmt --check, clippy --all-targets --all-features -D warnings (covers check), check-toolchain.sh, check-cli-no-gpui.sh: clean. test --test e2e: 5 passed. --lib repository::keys: 20 passed. key_material 41, key_storage 2, session_credentials 13, shared_key_registry 39, read_credentials 25: all passed.

Not rerun, since the change is only the local-unlock scope in keys/inspection.rs and the earlier green runs (comment 01MAR9541V588WXRBFFBHV9XDC) did not touch it: the SSH-harness targets and filters, --lib repository::transport, and the desktop scheduler tests. mutation_remote c4_resume_local_context_sync fails on main too, per the reviewer.

Next: re-review, then CI after the dispatcher publishes the branch.

— implementer, Hopper