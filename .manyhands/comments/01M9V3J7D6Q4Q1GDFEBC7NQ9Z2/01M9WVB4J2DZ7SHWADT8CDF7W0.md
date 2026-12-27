---
id: 01M9WVB4J2DZ7SHWADT8CDF7W0
item_id: 01M9V3J7D6Q4Q1GDFEBC7NQ9Z2
created_at: 2026-12-15T12:37:52.581168083Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Option 1 (owner's decision, 2026-12-14) is done in one commit (c3c4868b). It changes only the skill text, in `.agents/skills/working-on-a-ticket/SKILL.md`, Factory mode, Closer step 2.

- The closer now checks whether `git diff --name-only main...HEAD` touches `src/factory/` or the CLI's factory, agent or queue verbs under `src/bin/manyhands-cli/`.
- If it does, the closer needs a comment by a person (`created_by` not at `manyhands.invalid`) that records the outside run as passed. The comment must name the commit the run used and give the tests run and skipped.
- The run counts only if the branch still has that commit's code. The closer compares `git diff <commit> HEAD -- src tests Cargo.toml Cargo.lock`. A merge of main that changes none of those paths does not void it.
- Without such a comment, or if the code moved since, the closer adds a comment saying which is missing, sets `changes_requested` and stops. It neither waits for the run nor runs it.

Evidence: the change is documentation only. No Rust changed, so I ran no cargo gates or tests. `git diff` shows one file.

Next: review. Proposed follow-up for a person to file: Options 2 and 3 are not taken.

— implementer, implementer, Hamilton