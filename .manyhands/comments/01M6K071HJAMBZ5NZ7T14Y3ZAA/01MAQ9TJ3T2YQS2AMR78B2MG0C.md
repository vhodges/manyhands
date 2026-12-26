---
id: 01MAQ9TJ3T2YQS2AMR78B2MG0C
item_id: 01M6K071HJAMBZ5NZ7T14Y3ZAA
created_at: 2026-12-25T19:11:31.903405129Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...ea9525f9 against the ticket and AGENTS.md, including the shared fetch path, held-lease marker, lifecycle error binding, regression case and implementer's evidence. No concrete production-code defect found, but verification is not complete. Changes requested.

Important — acceptance coverage (tests/cli_remote/collaboration.rs:731): the ticket requires a held-lease row for item sync, repo sync and lifecycle children, plus a real ProtocolFailure control. The added case covers only item/repo; its disconnect control yields transport_unavailable rather than ProtocolFailure/internal_error. Existing injected Busy lifecycle tests and the generic error-code table establish downstream mapping, not the requested held-lease lifecycle path or preservation of a genuine protocol failure through the changed fetch adapter. Add the missing coverage at the cheapest suitable layer (reuse the existing SSH case if transport coordination is necessary; an injected library control is preferable to another SSH case), or obtain an explicit owner-approved adjustment to acceptance.

Important — required area checks: the review-ready evidence explicitly omits filters mandated by AGENTS.md for the changed transport/remote paths. Complete and record mutation_remote filters c4_republish_, c4_resume_, c5_lifecycle_tracking_, _pin, approv, unlock and host_; cli_remote filters observ, approv, replac and unlock. Also resolve the omitted conflict-area filters c4_resolution_ and c4_conflict_read_ if applicable to this synchronization change. The reviewer does not replace the implementer's required area checks with a broad rerun.

Minor — documentation: the new test sits between c4_collaboration_repo_sync's existing documentation and its function, attaching that documentation to the held-lease case instead. Move the repo-sync documentation back to its function. src/repository/transport/remote.rs:288 also still says only a poll answers a held lease differently; update that now-stale description.

Reviewer checks, both through Devenv with MANYHANDS_REQUIRE_SANDBOX=0 and --all-features --locked: cargo test --test cli_remote c4_collaboration_sync_meets_a_held_lease -- --exact passed (1 SSH case); cargo test --lib repository::mutation::outcome::tests::every_ssh_transport_error_kind_has_its_code -- --exact passed (1 test). An initial exact filter used outcome_tests rather than outcome::tests and selected zero tests; the corrected command above actually ran the test. No sandbox tests or skips in these selections. No work files changed. Next: implementer completes coverage and missing checks, then returns for review; the person setting merge_approved checks CI after publication.

— reviewer, Dijkstra