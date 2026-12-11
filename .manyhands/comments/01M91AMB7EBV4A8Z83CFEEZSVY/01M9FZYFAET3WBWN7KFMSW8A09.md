---
id: 01M9FZYFAET3WBWN7KFMSW8A09
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-10T12:48:15.567527581Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-10: the Cycle document, design and plan are ready for the owner's approval, at revision 5. Nothing has been built or tested; the only commands run were planning experiments with bubblewrap 0.12.0 and pasta (nixpkgs `passt` 2026_07_16) on the planning machine.

Documents (managed documents, each on its own branch, published): Cycle document `01M9EHCY4KG9R1P69EP608BCEQ` (docs/Cycles/wave-07-cycle-07-workers-sandbox.md, `aadcf86b`); design `01M9EHD0FNDB2AXT0BD8F6Q0FY` (docs/plans/2026-12-09-wave-07-cycle-07-workers-sandbox-design.md, `557fde5d`); plan `01M9EHD2VX67PFGVA2A87QH0HM` (docs/plans/2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md, `c89ff6e9`). Base: `origin/main` `c21a5394`, merged (not rebased) into this branch as `db157c91`; the branch is now at `8aa64923` after Cycle 06c's comment.

Owner decisions since the last checkpoint (1 to 7 are recorded above):

8. **Link-local addresses blocked with `ip`** (iproute2 a required tool).
9. **`sha1` a direct dependency** for the pack's trailer.
10. **The Nix daemon only for an untrusted operator** (a trusted Nix user is root-equivalent).
11. **Nested user namespaces allowed**, as a Known Limit.
12. **A custom harness's model in `model_args`**, a departure from the RFC's single argument list.
13. **`sandbox_paths` refuses credentials and Manyhands' data**, with links resolved.
14. **No resource limits in this Cycle**; a follow-up ticket at approval.
15. **AGENTS.md gains one sentence** on the local gate's need for the sandbox tools.
16. **A pack step that hangs or crashes flags the ticket** after a 10-minute deadline.
17. **The Nix daemon opt-in per machine** (`nix_daemon = true`), accepting that Nix builds reach the host's network.
18. **A seccomp program closes the kernel keyring** in every sandbox.
19. **Credential files inside `sandbox_paths` are masked.**

Review: round 1, three reviews (source 3 Blocking, 11 Important, 12 Minor; contract 1, 27, 21 and 11 owner questions; adversarial 2, 12, 7); round 2, scoped (1, 9, 20) and adversarial (2, 9, 9); round 3, scoped (2, 5, 11) and adversarial (2, 6, 10); then, by the owner's choice, one focused check of revision 4 (0 Blocking, 2 Important, 14 Minor), whose findings revision 5 applies without further review. Process handling is a table of required outcomes (K-7, K-8), built test-first with design checkpoints in Tasks 6a and 6b.

Open for approval: the documents; the named test edits E-1 to E-12 (E-10 changes two expected refusal codes); the owner's confirmation of design R-24, which reads decision 16's "a signal" as one the host did not send; the execution method (proposed: subagent-driven, Sonnet 5.5 at high effort as implementer, the most capable model for the design checkpoints of Tasks 6a and 6b and the final review); and the authorization to implement.