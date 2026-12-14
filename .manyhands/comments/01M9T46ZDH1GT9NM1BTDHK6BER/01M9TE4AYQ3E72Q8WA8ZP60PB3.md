---
id: 01M9TE4AYQ3E72Q8WA8ZP60PB3
item_id: 01M9T46ZDH1GT9NM1BTDHK6BER
created_at: 2026-12-14T14:08:29.364638337Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done (Option 1), commit 4ccdee35. In both skills/manyhands-factory/SKILL.md and .agents/skills/manyhands-factory/SKILL.md, the `factory clear` bullet and the Rules exception now say the person resolves a park with their own identity on the command line (`git -c user.name=... -c user.email=... merge <ref>`, and the same for any other commit the resolution makes), because the clone's own user.name/user.email are the factory's.

Evidence: `diff` of the two copies is empty; `git diff --stat` shows only those two files (4 lines each). No Rust or test changed and no test reads these files (grep of src and tests finds none), so I ran no cargo gate or test; the static gates cover Rust only and the tree is otherwise as main. Note: the skill has no numbered park steps, so I edited the two places that describe the resolution. Next: review.

— implementer, implementer, Hamilton