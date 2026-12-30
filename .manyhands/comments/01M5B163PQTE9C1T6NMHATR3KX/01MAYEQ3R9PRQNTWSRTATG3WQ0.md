---
id: 01MAYEQ3R9PRQNTWSRTATG3WQ0
item_id: 01M5B163PQTE9C1T6NMHATR3KX
created_at: 2026-12-28T13:51:55.21127774Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of 322ca176d: changes requested for missing verification evidence, not a new code defect. Read AGENTS.md, the ticket, all comments, the approved design and main...HEAD. Compared the current implementation with the previously passed ddb094ad8: discovery, item reads, guidance, desktop recovery and their regression tests are unchanged; subsequent source changes came from main. Both primary merges have empty code/schema remerge diffs. The earlier committed-deletion finding remains fixed. No new Blocking or Important code findings. No work files changed.

Important — outside-the-factory verification remains missing. The closer's finding (01MAYC7Z30G26VTEVJQ6E6FR8D) is not addressed by the latest implementer comment (01MAYE9P97D71T3MQ1SWMGGTZQ): it explicitly records only sandbox runs, and no comment by a person records the required external run. The branch still changes src/factory/choose_tests.rs, so AGENTS.md's Factory workers rule applies even though that change only adds reason: None to a fixture. Before merge approval, a person must run `devenv shell -- cargo test --all-features --locked --lib factory` and `devenv shell -- cargo test --all-features --locked --test cli factory::` outside the factory, then record the tested commit and results, including skipped tests. No implementation edit can replace this evidence; do not send it through another implementation-only run to satisfy the gate.

Reviewer check for the shared contract table changed by the latest main merge: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test read_contract published_enumerations_list_exactly_the_registered_values -- --exact` passed (1 passed, 0 failed, 0 ignored; no skips). Relied on prior review and implementer evidence for unchanged areas rather than repeating green suites. This check is not the required external run.

Next: obtain and record the outside-factory evidence on the current code, then return for approval; the person setting merge_approved must also check the dispatcher's latest branch CI run.

— reviewer, Dijkstra