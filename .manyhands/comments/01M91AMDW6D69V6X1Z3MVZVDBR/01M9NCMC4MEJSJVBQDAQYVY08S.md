---
id: 01M9NCMC4MEJSJVBQDAQYVY08S
item_id: 01M91AMDW6D69V6X1Z3MVZVDBR
created_at: 2026-12-12T15:06:08.530608974Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-12 (planning-a-cycle). Base: `origin/main` `2ea99834` merged into this ticket's branch as `020e4c53` (merged, not rebased; published). No build or test was run for this Cycle; every citation in the documents was checked by reading the source.

Split (decision 1): this Cycle builds and lands what the factory needs; Cycle 08b is vh-w8n63 (`01M9N86QJSJ10BE2TRAESHVF84`), filed today and depending on this ticket. This ticket's body was narrowed to the new scope (`42201e93`) and its title changed to match (`a4133774`).

Documents (managed documents, decision 7), all draft revision 3 and published: Cycle document `01M9N9C2WCV8P1SW6ZHKQJKYV5` (`docs/Cycles/wave-07-cycle-08-project-factory.md`, branch tip `6ab5ef73`); design `01M9N9C7Z6RTP0WJ4SBKADQ9WK` (`docs/plans/2026-12-12-wave-07-cycle-08-project-factory-design.md`, `efd73779`); plan `01M9N9CD0PWWAE1BZ51ZDMHTJB` (`docs/plans/2026-12-12-wave-07-cycle-08-project-factory-implementation.md`, `b156b588`).

Owner decisions so far: (1) the split; (2) the factory runs as a dedicated unprivileged account that Nix does not trust, set up by the owner from the laptop's NixOS flake in Cycle 08b, so workers get the Nix daemon and run Cargo through Devenv; (3) `tun = true` in factory.toml binds /dev/net/tun into the harness sandbox only, with a factory check probe; (4) implementer Claude Code on Sonnet, reviewer OpenCode on `openai/gpt-6.2-sol`, closer Claude Code (Sonnet chosen, Haiku allowed), OpenCode DeepSeek implementers to come; (5) each role's checks narrowed as AGENTS.md allows; (6) factory check's key and definition checks are local, count in ready and are skipped before setup; (7) planning documents as managed documents; (8) a passphrase key that ssh-agent does not hold reads ok, saying factory run will ask; (9) factory check opens the factory's registry as factory status does; (10) worker clones get gc.auto=0 and no commit-graph writes, in this Cycle; (11) the operating verbs' autonomy columns.

Reviews: round 1, two independent reviews of revision 1: source and feasibility 0 Blocking, 6 Important, 13 Minor; contract, consistency and completeness 1 Blocking, 11 Important, 17 Minor and 8 owner questions, four of which became decisions 8 to 11. Round 2, a scoped re-review of revision 2: 0 Blocking, 2 Important, 11 Minor, all applied in revision 3, which has not been independently reviewed.

Open for the owner: approve the three documents; approve the named test edits E-1 to E-13 and, in advance, any edit that only adds this Cycle's names, fields, rows or configuration to what a test pins; choose the execution method; authorize implementation. The gate runs every SSH-harness target once (about 1 h 36 min), because the key check reaches src/repository/keys/ and src/repository/transport/.

Proposed execution: subagent-driven, implementers on Sonnet 5.5 at high effort, and the most capable model for Task 1's design checkpoint (nested sandboxes with tun) and the final review.