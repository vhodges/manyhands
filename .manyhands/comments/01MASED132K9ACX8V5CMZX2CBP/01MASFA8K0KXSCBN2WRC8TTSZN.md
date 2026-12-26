---
id: 01MASFA8K0KXSCBN2WRC8TTSZN
item_id: 01MASED132K9ACX8V5CMZX2CBP
created_at: 2026-12-26T15:25:44.7930002Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Changed only tests/mutation_remote/resume.rs (commit "test: expect the canonical conflict in c4_resume_local_context_sync"): the case now expects reason CanonicalConflict, next_action Resolve, eligibility EligibleCanonical, and its doc comment says why (add/add of one canonical item, vh-a22w3). No product code changed.

Other users of leave_local_sync_conflict (comment.rs, conflict_read.rs, merging.rs, republish.rs, resolution.rs): read; none calls this conflict unsupported or external-only (their "external" mentions concern remote conflicts), so no edits.

Evidence (devenv, MANYHANDS_REQUIRE_SANDBOX=0 where tests ran):
- mutation_remote c4_resume_local_context_sync -- --exact: 1 SSH case passed
- mutation_remote c4_resume_: 17 SSH cases passed
- fmt --check, check --all-features, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: all clean
- test --locked --test e2e: 5 passed
No sandbox_or_skip tests were in the selected targets' run set beyond e2e's own skips. CI run of the branch not visible to me.

Out of scope, for the owner: add local_context_sync to the local_sync/integration row's mutation_remote filters in AGENTS.md.

— implementer, Hopper