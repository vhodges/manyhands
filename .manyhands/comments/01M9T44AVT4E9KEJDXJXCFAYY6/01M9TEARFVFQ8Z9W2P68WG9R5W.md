---
id: 01M9TEARFVFQ8Z9W2P68WG9R5W
item_id: 01M9T44AVT4E9KEJDXJXCFAYY6
created_at: 2026-12-14T14:11:59.835708269Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done (Option 1, skill text only). The implementer's step 6 in .agents/skills/working-on-a-ticket/SKILL.md, Factory mode, now says: run the static gates and only the tests relevant to the change, by exact name or module filter; never the whole fast tier or a whole SSH target between steps or to make sure; run a long command in the foreground with a timeout, never in the background. The '## Factory mode' heading is unchanged.

Evidence: devenv shell -- cargo fmt --check: clean. cargo check --all-features --locked: clean. cargo clippy --all-targets --all-features --locked -- -D warnings: clean. cargo test --all-features --locked --lib factory::project_tests:: (MANYHANDS_REQUIRE_SANDBOX=0): 1 passed (this_projects_definitions). No SSH target selected: no path in the Development table changed. No sandbox tests were relevant.

Next: review.

— implementer, implementer, Hopper