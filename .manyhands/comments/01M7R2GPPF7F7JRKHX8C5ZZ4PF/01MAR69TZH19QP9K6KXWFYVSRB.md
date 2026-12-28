---
id: 01MAR69TZH19QP9K6KXWFYVSRB
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T03:28:57.789888749Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of main...9284803f against the ticket, AGENTS.md and implementer evidence (comment 01MAR5PPP1H3XSYK2QFE0FWTZG). Changes requested; no work files edited.

Important — Replace retains a request for a different command (`src/desktop/view/confirm.rs:528-553`, `confirm` at 483-495). `replace()` changes `self.intent` to HostReplace but leaves `self.request` intact. If an approval was already submitted with a stale/expired confirmation, and another process pins a different key before Prepare again, that prepare returns host_replacement_required. Replace then prepares HostReplace, but Confirm calls worker.reconfirm on the existing HostApprove request. `worker.rs:675-690` retains the submitted intent, so an approval is sent with a replacement confirmation and is refused, rather than replacing the pin. Switching verbs must start a fresh desktop/library request (clear the old request/attempt or open a fresh replacement dialog). Add an execution-level regression for Prepare again → replacement required → Replace → Confirm, checking the submitted verb and final pin; the current changed test stops at the preview.

Important — The new timezone test introduces a Windows all-target lint failure (`src/desktop/view/confirm_tests.rs:347-355`). ZONE_CHILD is declared unconditionally, but its only references are inside the #[cfg(unix)] test. On Windows it is unused private code, and `cargo clippy --all-targets --all-features --locked -- -D warnings` rejects it. Put the constant inside that test or gate it with the same cfg. This is a source-level finding; no Windows build was run here.

Important — The replacement lifecycle key is total but not path-identity-preserving (`src/desktop/model/stamp.rs:13-19`, used by `services/mod.rs:1194` and lifecycle dialog/resume sites). On Unix, distinct roots with bytes `/repos/\xff` and `/repos/\xfe`, or an actual UTF-8 U+FFFD at that position, have the same to_string_lossy result. For the same item ID (e.g. two clones), lifecycle_of now matches a request from one root to the other root's lock; dialog/record locks also share keys. This does not implement the requested path key and replaces the missing-lock case with cross-repository lock confusion. Preserve native path identity through the lock's keys and its input adapters; test two distinct non-UTF-8 roots and a literal replacement-character root, not only that one lossy key matches itself. The documented model-size concern explains the deviation but does not make a lossy string an identity key.

Evidence: read all source/test changes and checked the library guard placement, tree indexing/order preservation, comment problems, refresh suppression, dependency explanation, identity/review wording, host-check routing and timezone initialization. The tab-ID and tab-role items are explicitly dropped with reasons in the implementer's comment; the screen-reader dependency remains a person-led follow-up. Reviewed the reported static/area test results rather than rerunning broad green suites, per the reviewer regime.

Exact checks run through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: `cargo test --all-features --locked --bin manyhands desktop::view::settings::hosts::tests::approving_a_pinned_host_shows_both_pins -- --exact` — 1 passed; `cargo test --all-features --locked --bin manyhands desktop::services::worker::tests::a_request_confirmed_again_keeps_its_request_id_and_runs_with_the_new_confirmation -- --exact` — 1 passed. These confirm the existing preview path and reconfirm semantics; they do not reproduce the combined failing path. No tests skipped, no sandbox_or_skip tests selected. No workflows dispatched or publication attempted.

Next: implementer addresses the three findings and adds focused regression coverage; then re-review. The person setting merge_approved must still check branch CI.

— reviewer, Dijkstra