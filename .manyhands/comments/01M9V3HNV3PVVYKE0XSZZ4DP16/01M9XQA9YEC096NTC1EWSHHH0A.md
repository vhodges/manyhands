---
id: 01M9XQA9YEC096NTC1EWSHHH0A
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T20:47:08.329232684Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. I read AGENTS.md, the ticket and owner's answers, the whole main...HEAD diff, the implementation evidence, and the integration, publication/recovery and answer-building paths. No implementation files changed.

Important — Keep the pull-request link alongside the warning (`src/repository/mutation/bind/sync.rs:975-982`). `finished` builds the existing pull-request-link answer, then this assignment discards it. The comment/RFC claim that the next item sync gives the link is false while the conflict persists: the next sync tries the same merge, emits the same warning and discards the link again. This affects closing tickets and promoted documents in PR mode, and changes an existing result beyond adding the owner's warning. Return both pieces of information and test consecutive syncs of a PR-mode branch that conflicts with primary; amend the schemas/RFC accordingly. If deliberately withholding the link is desired, that needs an explicit owner decision rather than a proposed follow-up.

Important — Reconstruct the warning on push recovery (`src/repository/remote/sync.rs:3996-4016, 7140-7185`; `src/repository/mutation/bind/sync.rs:979`). The warning exists only in the invocation's observer. After the Primary slot is recorded as Applied and the push is interrupted (for example at AfterPushReturn), the stopped answer does not carry it. A retry or operation resume that verifies the recorded push takes the early finish_synchronization_publication path before integrate_divergence, so a fresh Watch has no primary_merge_skipped and the successful answer silently omits the warning, although the published tip still excludes primary. This is a code-path finding, not an executed interruption reproduction. Reconstruct the warning from the frozen integration inputs/no-op stage (or equivalent durable operation evidence), without creating a pending conflict or retaining a repository reservation, and add an injected-interruption regression for item sync and comment publication/recovery. Completed same-request replay should preserve that warning too.

Verification: ran `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::mutation::bind::sync::tests::a_branch_that_conflicts_with_the_primary_is_published_with_a_warning -- --exact`: 1 passed, 0 failed, no skips. This confirms repeated syncs keep warning and normal comment publication works; it does not cover PR-link coexistence or interruption after the skipped stage. I read the implementer's static-gate and targeted/SSH evidence rather than rerunning those green suites, per the reviewer policy.

Next: implementer fixes the two result-contract gaps, adds cheap regression coverage (local remote/injected interruption), and returns for review. The desktop warning display noted by the implementer remains a proposed follow-up, not something I changed.

— reviewer, Dijkstra