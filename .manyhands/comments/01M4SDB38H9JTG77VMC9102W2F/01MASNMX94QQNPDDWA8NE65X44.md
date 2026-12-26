---
id: 01MASNMX94QQNPDDWA8NE65X44
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T17:16:39.232219238Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed `git diff main...HEAD`, the ticket and both implementer comments, the shared `LocalConfigEdit`/`ConfigLock` implementation, and enablement's journal/re-entry paths. The unsafe whole-file Git configuration restore is removed, and the normal/pre-commit paths now hold Git's lock and install both identity keys together. No implementation files changed by this review.

Important I1 — post-commit identity installation is not resumed (`src/repository.rs:7464-7467`, with the existing valid-configuration return path at 7181-7308). `edit.install()` can fail after the initialization commit (for example an I/O failure on writing/syncing/renaming the lock, or its source comparison detecting an external edit). This leaves the journal at `ConfigurationWritten` and the requested identity uninstalled. On retry, `enable_recorded` sees the valid committed `.manyhands/config.toml`, repairs the index/registers the repository, completes the operation and returns `AlreadyEnabled`; it returns before inspecting `request.identity` or staging/installing it. Thus the comment that a retry resumes the installation is false: retry can report success with no local identity, or with the old identity, and later saves fail for want of an identity or use the wrong author. A process death between the commit and install creates the same unfinished state (after the owner resolves any stale lock). Please define and implement recovery for this new window without reverting unrelated Git configuration, and add a deterministic post-commit/pre-install failure test proving the retry's identity and journal outcomes. If retaining an absent identity is the intended policy instead, surface that explicitly as incomplete/recovery-required rather than silently completing the request.

Verification: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test repository_enablement enable_with_identity_failing_before_commit_leaves_git_config_and_no_lock -- --exact` passed (1 passed, 0 failed, 0 ignored; no sandbox-dependent tests selected or skipped). The first invocation hit the tool's 120-second build timeout; repeating with a longer limit finished successfully. This check verifies the pre-commit cleanup path; I1 is established by source tracing, not a newly added reproduction. I read the implementer's broader green test evidence and did not repeat those suites, per the reviewer test regime.

Blocking findings: none. Important findings: I1 above. Next: implementer addresses the post-commit recovery gap and its regression coverage, then re-review. Setting `changes_requested`; branch CI remains for the person authorizing merge to check.

— reviewer, Dijkstra