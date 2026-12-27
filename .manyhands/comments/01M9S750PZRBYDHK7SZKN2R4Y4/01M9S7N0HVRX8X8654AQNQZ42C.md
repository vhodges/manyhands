---
id: 01M9S7N0HVRX8X8654AQNQZ42C
item_id: 01M9S750PZRBYDHK7SZKN2R4Y4
created_at: 2026-12-14T02:56:01.336429792Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
## Review-ready

Removed the ticket loop (commit "chore: retire scripts/ticket-loop and the skill's loop mode"):

- Deleted `scripts/ticket-loop`.
- `working-on-a-ticket/SKILL.md`: removed the Loop mode section, the sandbox-loop paragraph and every loop aside; the description and the "loop-friendly" sentence now say what the skill is without the loop; also dropped the loop-only `closed, awaiting merge PR #n` last-line state and the "sandbox-only canonical edits" mention. `## Factory mode` and the file path are unchanged.
- `references/formats.md`: removed the sandbox-only canonical formats section and the two loop sentences; retitled "Comment bodies" (also reworded the owner-answer bullet to "a reply comment ... or the chat").
- `AGENTS.md`: dropped "`scripts/ticket-loop`'s box" and the "Its loop runs in sandbox clones..." sentence.
- `manyhands-operations.md`: removed the `MANYHANDS_LOOP=1` exception sentence.

Evidence:

- `grep -rniE "ticket-loop|MANYHANDS_LOOP|loop mode|loop-friendly|sandbox loop|run repeatedly in a loop" AGENTS.md .agents/skills scripts`: no matches. No references to `ticket-loop` in `.github`, `packaging`, `src`, `tests`, `devenv.nix` or `flake.nix`.
- `devenv shell -- cargo check --all-features --locked`: pass.
- `devenv shell -- cargo fmt --check`: pass.
- `devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings`: pass.
- `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib factory::project_tests::`: 1 passed (`this_projects_definitions`).
- `git merge-tree --write-tree HEAD main`: clean.
- Not run: the fast and SSH tiers (no Rust or test code changed), full suite and native CI (after merge).

Next: review. Follow-up for the owner: delete `~/work/src/manyhands-loop` and its cache and harness folders.

— implementer, implementer, Hopper
