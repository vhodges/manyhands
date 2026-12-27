---
id: 01M94YNB9MG8HB35Z86JTCS90V
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-06T05:54:20.227287023Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 04, vh-r0fxr (01M91AM397WJBTKNPQ4TMS3ZZ5), whose Cycle document, design and plan the owner approved on 2026-12-05. Implementation is starting and nothing has landed yet; the names below are as planned, and the execution ledger on that branch (docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-execution.md) records any change.

The guard and the approval check can read the workflow as manyhands::factory::Workflow (src/factory/): statuses, approval, reserved_statuses, reserved_fields, serves, queues and actions, with is_reserved_status, is_reserved_field, action_for(status) and close_status(). The reserved statuses are the approval status plus reserved_statuses; the reserved fields are queue, assignee, worker, worker_since plus reserved_fields. A workflow attaches close to at most one status and never to a reserved one (the RFC's approval check step 5 relies on that). An agent's may_set is AgentDefinition::may_set; it names no reserved status, and an empty or absent may_set means the agent may set no status.

Definitions are read from Git objects at a branch tip by read_definition_set(repository, tip). Unknown keys make a file invalid (Cycle 04 decision 4), and every problem is reported with its location.