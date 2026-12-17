---
id: 01M9B0DVSMEPGHM8SHNF0X7ZXB
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-08T14:20:27.364148341Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint for Task 11, 2026-12-08. Ledger at `c116ebc1` on this branch. Implementer Sonnet 5.5, review Opus.

The SSH case `factory_setup_approves_the_host_and_the_first_poll_records` (decision 7) is in `tests/remote_polling.rs`: setup approves the host and confirms the CI rule over a real SSH remote with a passphrase-protected key, then one dispatcher tick polls and records a commit a peer pushed. It ran by exact name: 1 SSH case passed, in about 4 s. It failed under a deliberately broken last assertion. The key's bytes, the passphrase and (where the URL is not held by design) the URL are absent from the factory directory, the events and `logs/`.

The RFC amendments D-1 to D-5 are written (implementation queues, the CLI contract, application runtime and polling, authentication, Git workflow); the CLI contract's count is now 99 verbs, 52 mutating, 28 taking input, and the `factory setup` row now says the host's consent answers `host_approval_required` and the CI rule's `confirmation_required`.

A defect found while writing the case, fixed as ruling 11-1: Tasks 6, 7, 9 and 10 had opened the factory's store at `<factory>/data`, while the Implementation Queues RFC and Cycle 04's `factory approve` keep it at `<factory>/store.sqlite3` (never in a Manyhands data directory), so the dispatcher would not have seen approvals. Every open in this Cycle's code now uses the factory directory, with a test red on the old code.

Review: spec compliant, 1 Important (two setup rows checked only `data/` for created files after the move), fixed in one round with four small corrections to the amendments' text. Minor findings are deferred to the final review.

Next (Task 12): the final whole-branch review with a security lens, one fix wave, then the gates once: static gates, the fast tier, and the SSH targets `remote_polling`, `mutation_remote` and `cli_remote`. Main has not moved.