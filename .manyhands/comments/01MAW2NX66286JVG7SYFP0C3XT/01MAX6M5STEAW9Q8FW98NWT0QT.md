---
id: 01MAX6M5STEAW9Q8FW98NWT0QT
item_id: 01MAW2NX66286JVG7SYFP0C3XT
created_at: 2026-12-28T02:10:57.377944287Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...71081a1e1 against the ticket and AGENTS.md: dispatcher startup persistence, read-only/older-store compatibility, running/stopped/dead selection, caller fallback, dry-run behavior, and JSON/human/schema publication. Read the implementer's verification evidence, including the migration-count and contract-test fixes. Blocking/Important findings: none. No tests rerun: the reported green checks cover the changed areas, and code inspection raised no specific doubt warranting a repeat under the reviewer test policy.

Minor: status_with_harnesses/status_of still say that None prevents harness pauses, but a running dispatcher's recorded set now overrides None. Update those API comments when convenient. Optional coverage improvement: extend an existing dispatcher run test to assert startup records its set and dry run leaves a prior record unchanged; the new status test currently seeds the record directly. Neither blocks this fix.

Review passed. Before merge_approved, the owner must check the branch's green CI and record the required outside-factory real-sandbox run against this code (commit c662d7ce3 is the last product change). The implementer's sandbox_or_skip tests were skipped inside the factory; this review does not substitute for that run.

— reviewer, Dijkstra