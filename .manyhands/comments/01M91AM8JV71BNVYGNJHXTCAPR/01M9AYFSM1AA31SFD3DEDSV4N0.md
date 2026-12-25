---
id: 01M9AYFSM1AA31SFD3DEDSV4N0
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-08T13:46:33.513433199Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint for Tasks 8 to 10, 2026-12-08. Ledger at `6203b3da` on this branch. Implementer Sonnet 5.5, reviews Opus. New rows and tests ran red against stubs or the old code before their code; static gates clean at each task's commit (the implementers' runs); each changed test run by exact name.

Task 8, the two result codes (`248869b7..a1fbf5b1`): `platform_unsupported` and `factory_running` in the registry, `outcome.rs`, the read mapping, both schemas, the CLI contract (an amendment paragraph, no recovery-table rows, ruling T0-1), the errors skill and the API audit's code lists; setup's own code type folded into `ResultCode` (ruling 6-2). Review: 1 Important, a reason text in `collaboration_exits.rs` rewritten beyond the named edit E-8; the owner approved it as E-14 (decision 18), no code change.

Task 9, the catalog and `factory stop` and `factory status` (`3469cfe4..a53079f3`): the four verbs in the catalog, the two handlers with the lock path and the process probe as parameters, their schemas and goldens, the CLI contract's taxonomy rows; ruling 9-1 (no factory directory path at all answers `invalid_path`). Review: 2 Important (the stop request was timed before the `running` read; `--now` was described as an immediate stop), fixed in one round with rulings 9-2 (the contract's rows state decision 11) and 9-3 (no task numbers in published text).

Task 10, `factory setup` and `factory run` at the CLI (`161ae295..9cb32573`): the two handlers, one terminal shared by the consents and the passphrase prompt, decision 11's terminal rule for the two verbs, the event writer, the `factory_setup` schema and golden; ruling 10-1 (refusal order). Review: 2 Important (`factory run`'s refusals carried `data` null; setup polled outside a Ctrl-C window, so an interrupted setup would block later ones), fixed in two rounds with rulings 10-2 (a `factory_run` schema for the answers before the dispatcher starts), 10-3 and 10-5 (published reasons in plain words, no Rust debug output or backend error text) and 10-4 (the data directory opened before the store, so a refusal creates nothing).

Minor findings are deferred to the final review (listed in the ledger). Main has not moved since the last merge. Next: Task 11, the SSH case (setup approving the host and the first poll recording) and the RFC amendments.