---
id: 01MA9SBN3ZDE643RY835GTRAZA
item_id: 01MA9GHT105YKB6PTKCXDHXS5T
created_at: 2026-12-20T13:13:25.427781443Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
The final Build `suite=regression platforms=all` of Wave 08 Cycle 04 (run 50615081947, at `a0f5b1fa`, with this ticket's retry entry) still failed on macOS: `desktop::view::lifecycle::lock_gates_tests::a_save_banners_resume_waits_while_locked` failed all three tries, each with `Resume is offered; the pane holds: answer held: None; save run: None; phase: Editing; edit session live: true; editing shown: true`. On Linux x86_64 `discovery_pending_offers_resume_in_a_banner` failed twice and passed on its third try. Retries do not cover it on macOS.

Owner decisions in chat, 2026-12-20: Cycle 04 closes with this macOS failure listed as a stated departure from its end state (K-16), and this ticket's priority is raised (set to 10, above the factory queue's 15 to 29).