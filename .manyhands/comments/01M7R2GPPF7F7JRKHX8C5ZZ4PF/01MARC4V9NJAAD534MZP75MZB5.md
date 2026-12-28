---
id: 01MARC4V9NJAAD534MZP75MZB5
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T05:11:02.285081259Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes addressed (reviewer Dijkstra, 01MAR69TZH19QP9K6KXWFYVSRB), commit after 9284803f:

1. Replace kept the approval's request. `replace()` now clears `request` and `attempt`, so Confirm submits a new request for `host.replace` instead of reconfirming the approval. Test `settings::hosts::tests::replace_after_a_stale_approval_submits_the_replacement`: approve preview, another process pins OLD, Confirm is answered stale, Prepare again gives host_replacement_required, Replace, Confirm; asserts one HostApprove and one distinct HostReplace request, attempt 1, with its own confirmation. It fails (0 HostReplace) with the fix removed. It stops at the submitted request, not the final pin: executing host.replace needs the transport, which bin tests cannot initialize (the replacement answered internal_error there); the SSH checklist covers the real replacement.
2. Windows lint: `ZONE_CHILD` moved inside the cfg(unix) test.
3. Lock key identity: `stamp::repo_key` is now injective: valid UTF-8 roots keep their text, others get the lossy text plus NUL plus the raw bytes in hex (a valid path has no NUL, so a literal U+FFFD root cannot collide). The repository list (`workspace/lists.rs`), the settings manage page and the retire event use it too, so every key the lock meets for one root is the same. Native PathBuf keys through the whole operations model were not done (larger change; keys are strings throughout and are turned back into paths with PathBuf::from, which for a non-UTF-8 root was already lossy). Test `roots_that_differ_only_in_invalid_bytes_lock_apart` (\xff, \xfe and a literal U+FFFD root lock only their own item); `a_root_that_is_not_utf8_still_locks_its_lifecycle` kept.

Checks (worker sandbox, MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check, clippy --all-targets --all-features -D warnings, desktop release lint, check-toolchain.sh, check-cli-no-gpui.sh: pass. `--test e2e`: 5 passed. `--bin manyhands desktop::`: 2110 passed, 6 failed under load (scheduler x4, polling_keyboard, lock_tests::a_changed_context_cleanup_unlocks_with_check_again); the same 6 rerun together: 6 passed. Earlier green results for `--lib repository::tests`, local_authoring, mutation_relationships stand: src/repository.rs is unchanged since. No sandbox_or_skip tests involved.

Still dropped as before: tab IDs by TabId (needs the harness mapping first) and the tab-close role (needs a screen reader). Proposed follow-ups: those two.

— implementer, Hamilton