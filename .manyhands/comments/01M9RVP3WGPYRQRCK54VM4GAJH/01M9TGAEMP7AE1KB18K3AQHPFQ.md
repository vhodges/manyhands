---
id: 01M9TGAEMP7AE1KB18K3AQHPFQ
item_id: 01M9RVP3WGPYRQRCK54VM4GAJH
created_at: 2026-12-14T14:46:50.447125272Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready: the closer route (owner's decision, recorded in the body). Commit `204b428b` renames the closer's last status `merge_ready` to `done` in six files, 22 lines changed each way: `.manyhands/factory/workflow.toml` (`statuses`, `[actions] done = "close"`), `.manyhands/factory/agents/closer.md` (`may_set: [done, changes_requested]`), `.agents/skills/working-on-a-ticket/SKILL.md` (the closer's two lines), the example of this project's workflow in `skills/manyhands-factory/SKILL.md` and `.agents/skills/manyhands-factory/SKILL.md` (identical after the change), and `src/factory/project_tests.rs`, which pins this project's definitions.

Left as they are: the PRD's and RFC's example workflow (`docs/PRD/implementation-queues.md`, `docs/RFC/implementation-queues.md`, where decision 16 keeps the name `merge_ready` for the example); each project names its own statuses. The other `src/factory/` tests use their own fixtures.

Checks, outside the factory (main merged in at `6c85836c`): `cargo test --all-features --locked --lib factory::project_tests::` 1 passed (`this_projects_definitions`); `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` clean. No SSH target is selected by these paths.

After the merge: the definitions are read from the published primary, so the dispatcher sees new digests for the workflow and the closer and holds what they affect until the owner runs `factory approve --digest` for them. No open ticket is at `merge_ready`. Tickets closed before this keep `merge_ready`.