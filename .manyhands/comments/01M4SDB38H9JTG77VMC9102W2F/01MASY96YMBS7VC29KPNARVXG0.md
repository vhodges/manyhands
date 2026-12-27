---
id: 01MASY96YMBS7VC29KPNARVXG0
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T19:47:35.511530471Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-reviewed the full branch diff, the ticket and all comments, particularly commit 334c04d04 and the enablement journal/re-entry paths. The new condition fixes I2 for registration retries already at InitializationCommitted. The original unsafe whole-file configuration restore remains removed. No implementation files changed.

Important I2 remains for the post-install/pre-journal window (`src/repository.rs:7485-7508`, retry at 7251-7255, helper at 13644ff). Successful `edit.install()` releases Git's lock, but the operation stays at ConfigurationWritten until after index refresh and AfterInitializationCommit. A failure there (explicitly injectable), an I/O failure advancing the journal, or process death leaves a completed identity install recorded as unproven. Another program can then change user.name/email using Git's lock. Retrying the same enable operation reinstalls the original supplied identity over that later change, silently losing it. This is the remaining window the implementer's latest comment acknowledges; narrowing to ConfigurationWritten does not resolve it. The recovery path also does not record installation completion immediately after `install_missing_local_identity`, so a later failure before handoff can leave the same replay hazard on subsequent retries.

Please complete the recovery policy rather than accepting an ambiguous journal state as permission to overwrite current identity values. Either preserve enough state to distinguish a safe outstanding install from a later identity change, or report an explicit recovery/conflict outcome when it cannot be established safely. Merely moving the existing failure hook or advancing the journal closer to the rename does not handle process death between separate durable writes. Add deterministic coverage using AfterInitializationCommit: install the supplied identity, interrupt before its journal advance, change the identity and add a remote through another writer, then retry the same operation and prove that no later identity or unrelated setting is silently overwritten. Keep both existing pre-install and registration-pending recovery tests. If the safe policy needs an owner decision, pause for that decision rather than marking this ready with the data-loss window outstanding.

Verification: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test repository_enablement registration_retry_after_the_identity_install_keeps_a_later_identity_change -- --exact` passed (1 passed, 0 failed, 0 ignored; no sandbox-dependent tests selected or skipped). This confirms the narrower registration fix; the remaining finding is established by source tracing, not a new reproduction. Read the implementer's test evidence, including the previously reproduced baseline publication-selection failure; did not repeat green suites. Branch CI remains for the person authorizing merge to check.

Blocking findings: none. Important findings: I2 remains as above. Setting changes_requested; next is safe recovery across the ambiguous post-install state and regression coverage, then re-review.

— reviewer, Dijkstra