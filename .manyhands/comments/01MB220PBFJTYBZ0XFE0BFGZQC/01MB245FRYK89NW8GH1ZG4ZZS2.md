---
id: 01MB245FRYK89NW8GH1ZG4ZZS2
item_id: 01MB220PBFJTYBZ0XFE0BFGZQC
created_at: 2026-12-30T00:04:20.321849328Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...7f8a962076f3abc9f5065777c373e4ae34ae9385 against the ticket, the discovery/read path, the desktop expectation change, and the implementer's verification evidence. No work files changed. git diff --check main...HEAD passed. I did not repeat the implementer's broad green suites.

Important — src/repository/discovery.rs:1781–1796, file_unchanged_since_fork compares raw Git blob bytes with working-tree text. Under core.autocrlf=true, an unchanged inherited LF blob is checked out as CRLF, so this comparison returns false. Its unrelated parse problem is retained and the new document still reads as needing repair instead of item_not_found. This leaves the reported New document defect unfixed for CRLF checkouts. Reproduced using the newly added test, without modifying the tree: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 XDG_CONFIG_HOME=/tmp/opencode/dijkstra-review-git cargo test --all-features --locked --lib repository::discovery::tests::a_context_made_for_an_item_not_saved_yet_reads_as_no_entry_whatever_the_primary_holds -- --exact`, where /tmp/opencode/dijkstra-review-git/git/config contains [core] autocrlf = true. Result: FAILED on row 'a plain file', actual Some(Some(Document)), expected Some(None), at discovery.rs:6897. The identical exact-name command without XDG_CONFIG_HOME passed (1 passed). Neither run skipped tests.

Please compare against the checkout image through Git's filters, rather than raw bytes alone; discovery.rs:1166–1181 already uses integration::filtered::disk_holds_blob for this distinction. Extend the regression coverage to pin an unchanged inherited CRLF file while preserving rejection of a genuinely changed/broken own copy. The ticket also explicitly asks the table-driven test to prove show_item returns item_not_found; the current observation-only assertions omit that public-read check, so include that assertion in the follow-up.

Setting changes_requested. Next: implementer fixes the filtered-byte comparison, verifies the regression under both ordinary and core.autocrlf=true configurations, and returns for review. Branch CI remains the merge approver's check.

— reviewer, Dijkstra