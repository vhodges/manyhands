---
id: 01MAQ0NF1KYCDMY0Q5V7Y18SER
item_id: 01M4EHGEBHGMJ2B3BKH9NDW5JJ
created_at: 2026-12-25T16:31:19.710072451Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start and review-ready in one run (the ticket was already `implementing`).

Cause: `observe_configuration` in the indexer's primary observation stat'ed `.manyhands/config.toml`, but `read_primary` then read it again with a plain `fs::read`, so a FIFO at the path blocked the refresh while it held the repository's exclusive lock; no size cap applied anywhere in the observation. The write and sync paths (`repository.rs`: enable's before-image, publication configuration rewrite, missing-index refresh, worktree-matches-head checks, `read_configuration`; `local_sync/observe.rs`) also read it plainly.

Change (commit on the ticket branch): the observation now reads the configuration once through the F1 guarded reader (`guarded_configuration_file`: no links, non-blocking open, 64 KiB cap) via a new `Recording::read_configuration`, which records the stat and hash as before. A FIFO, link, device, oversize or non-UTF-8 file is an Invalid configuration with a problem and no stored source; the context is Unverified. The write/sync paths use a new `read_configuration_bytes` over the same reader (a refused file is an I/O error, nothing at the path is `None`). A valid file reads byte for byte as before. The unused `Recording::read` is removed.

Test: `repository::discovery::tests::unreadable_configurations_are_problems_and_the_observation_returns` puts a FIFO, and separately a 64 KiB+ file, at the path and observes on a thread with a 30 s bound. Before the fix the FIFO case failed with "the observation of a pipe did not return"; after, it passes. Existing tests pin a valid file's behavior.

Checks (all through devenv, MANYHANDS_REQUIRE_SANDBOX=0, all green): `cargo fmt --check`, `cargo check --all-features --locked`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, `cargo test --locked --test e2e` (5 passed). Area tests: `--lib repository::discovery` (59), `repository::basis` (2), `repository::tests` (24), `repository::local_sync` (167); targets `local_authoring` (147), `mutation_relationships` (28), `discovery_rebuild` (80), `recovery_foundation_gate` (52), `journal_rejection` (26), `read_status` (30), `read_repository` (38). An earlier whole `--lib repository::` run hit my 50-minute timeout with no failure in the 1351 tests it had finished; I narrowed to the modules above instead. Not run: the `mutation_remote`/`cli_remote` SSH cases (no SSH harness case touches this reader; the sandbox tests skip in a worker anyway). The non-Unix `guarded_configuration_file` is unchanged and not compiled here.

Next: review. Proposed follow-up (not done): the item-source reads in discovery.rs (`recording.read_to_string` at ticket/document sources) are plain reads too, though they are stat-guarded.

— implementer, Hamilton