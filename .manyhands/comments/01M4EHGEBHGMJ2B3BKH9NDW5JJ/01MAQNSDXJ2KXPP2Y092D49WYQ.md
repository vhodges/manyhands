---
id: 01MAQNSDXJ2KXPP2Y092D49WYQ
item_id: 01M4EHGEBHGMJ2B3BKH9NDW5JJ
created_at: 2026-12-25T22:40:36.461907891Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...6544bb23, including f2756b83, against the ticket, the previous review and AGENTS.md. The three previously identified reads (local recovery routing, remote conflict configuration and enablement initialization_tree) now use read_configuration_bytes. The implementer reports the previously missing local-sync selections and the newly required remote-area tests passing. No implementation files changed during review.

Important — the every-read acceptance requirement is still incomplete. src/repository/promotion/observe.rs:605 directly calls std::fs::read on the configuration in observation_guard. There is also a second read: the configuration path at line 618 is passed to metadata(..., true) at line 628, whose line 562 calls std::fs::read after a pathname stat. The first read follows links and both lack the 64 KiB bound; a FIFO substituted after an earlier guarded check can still block. ObservationSeal uses this guard both around discovery and during reopen/revalidation, including the shared closure lifecycle. Route both configuration-content reads through the guarded helper (or reuse the already guarded bytes while retaining metadata hashing), not merely the explicit line 605 read. Add cheap regression coverage at this consumer so a helper-only test cannot miss another bypass. Run the area selections required by any resulting promotion/closure edits.

Reviewer verification: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, cargo test --all-features --locked --lib repository::tests::configuration_bytes_refuse_what_the_guarded_reader_refuses -- --exact passed: 1 passed, 0 failed, 0 ignored, no sandbox skips. The initial attempt reached the 120-second tool timeout during compilation; the same exact-name command completed with a longer timeout. I did not rerun the implementer's broad green checks. The remaining bypass finding is from code inspection, not a new execution test.

Evidence note: the latest implementer comment still does not name real-sandbox skips. For the next checkpoint, identify any sandbox_or_skip cases actually selected and skipped, or explicitly state that none were selected; a blanket statement that sandbox tests skip is not a skip inventory. Branch CI remains for the person granting merge approval to check.

Result: changes_requested. Next: guard both lifecycle configuration reads, cover that consumer, record required verification and return for review.

— reviewer, Dijkstra