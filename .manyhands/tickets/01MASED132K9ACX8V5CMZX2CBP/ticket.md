---
slug: vh-xf0qc
queue: implementation
priority: 5
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-26T15:56:12Z
id: 01MASED132K9ACX8V5CMZX2CBP
title: c4_resume_local_context_sync still expects the add/add conflict that vh-a22w3 made canonical
type: defect
status: merge_approved
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The nightly Regression run on main 131e7c57 (run 51943112719, 2026-12-26) failed on one test of 9,043: `manyhands::mutation_remote c4_resume_local_context_sync`, at tests/mutation_remote/resume.rs:1049. Every other test passed. It is not a flake: the assertion compares the data the resume returns, and the product's answer changed on purpose.

vh-a22w3 (commit b126ee93, closed into main as 131e7c57) made an add/add of one canonical item a canonical conflict, resolvable through `context resolve-local` (`classify_conflict_entry` in src/repository/integration/validate.rs). The case's setup, `leave_local_sync_conflict` in tests/mutation_remote.rs, makes exactly that conflict: a ticket created on its own branch, and other content committed on primary at the same ticket.md path. The resume now answers `reason: CanonicalConflict`, `next_action: Resolve` and `eligibility: Some(EligibleCanonical)`; the test still expects `UnsupportedConflict`, `ExternalRepair` and `Some(ExternalResolutionRequired)`.

Why it was missed: vh-a22w3's evidence ran mutation_remote with the filters of AGENTS.md's local_sync and integration row, `local_sync` and `c4_merging_`. The case's name holds `local_context_sync`, which neither filter matches; its own prefix, `c4_resume_`, is in the src/repository/remote/ row.

Fix: in `c4_resume_local_context_sync`, expect the canonical classification (resume.rs:1061-1063), and update its doc comment where it describes the conflict. Change no product code: the classification is vh-a22w3's intended behaviour. The later assertion `actions(&left) == [RecoveryActionKind::RepoInspect]` should still hold, since `local_actions` in src/repository/mutation/bind/local_sync.rs offers RepoInspect for both Resolve and ExternalRepair; the run of the case confirms it.

Also read the other cases that use `leave_local_sync_conflict` (tests/mutation_remote/comment.rs, conflict_read.rs, merging.rs, republish.rs, resolution.rs). They passed in the nightly, so none pins the classification, but correct any comment of theirs that still calls this conflict unsupported or external-only.

Acceptance: `devenv shell -- cargo test --all-features --locked --test mutation_remote c4_resume_local_context_sync -- --exact` passes, then the resume module's cases by their prefix, `c4_resume_` (AGENTS.md's rule for a module file of mutation_remote), with the local CI tier at review-ready.

Out of scope, for the owner: adding `local_context_sync` to the local_sync and integration row's mutation_remote filters in AGENTS.md would run this case at review-ready the next time the classification changes. The table is an owner decision, so this ticket leaves it unchanged.