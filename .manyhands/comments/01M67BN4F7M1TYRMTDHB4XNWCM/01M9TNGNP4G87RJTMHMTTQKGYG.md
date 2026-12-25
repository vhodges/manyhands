---
id: 01M9TNGNP4G87RJTMHMTTQKGYG
item_id: 01M67BN4F7M1TYRMTDHB4XNWCM
created_at: 2026-12-14T16:17:33.610757228Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA 53becf98 (main already merged).

Plan:
1. Create tests/cli_remote/exits.rs with CASES holding the three cases renamed c4_exits_transport_refusals, c4_exits_index_hand_off_refused, c4_exits_poll_holds_the_reservation; remove them (and their doc comments, FAIL_HAND_OFF, the now-unused approve use) from interruption.rs and fix its module doc.
2. Share instead of copy: make collaboration.rs's R1-R6, C1, C2 pub(super) and import them in exits.rs and interruption.rs (drop interruption's copies); share FAIL_HAND_OFF from one place (pub(super) const in exits.rs, used by tests/mutation_remote only as a comment reference, since that is a separate target); share approve() with the other users in interruption.rs (pub(super) in interruption.rs or unlock.rs).
3. Chain exits::CASES in tests/cli_remote.rs; update ROWS and the stale references (lifecycle.rs comment, collaboration_exits.rs) to the c4_exits_* names.
4. Gate module-level items that only cfg(unix) code uses so a Windows build has no dead_code.

Acceptance -> proof: ROWS name the new cases and every_c4_reference_names_an_existing_case passes (--test cli collaboration_exits); the three moved cases run by exact name through --test cli_remote (and I will report whether the SSH harness starts in this worker); fmt, check, clippy over the tree; no src/ change.
— implementer, implementer, Hamilton