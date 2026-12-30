---
id: 01MAC78E6Q1W08TSEK1401VWSK
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T11:54:49.312589208Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 2 done (2026-12-21): for a failed SSH case the harness now prints the panic's source location in every SSH target, and in the 7 output-privacy targets its message after a check for the case's probes in raw, escaped and Debug forms and for the case's isolation directory's random name; a message that holds one, or is too long, is withheld; the case's exit code and a watchdog stop print as numbers (commit `3424e78f`, `tests/support/ssh_harness.rs` only). Tests run by exact name: the 12 cases that call `raw_output_regression` or run a privacy control, all ok; clippy and fmt clean; a by-hand failing assert in `document_promotion` and `cli_remote` printed the expected lines and was discarded. Task review approved; seven Minor findings deferred to the final review.