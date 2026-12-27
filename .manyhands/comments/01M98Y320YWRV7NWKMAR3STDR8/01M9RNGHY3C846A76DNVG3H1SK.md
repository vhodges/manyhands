---
id: 01M9RNGHY3C846A76DNVG3H1SK
item_id: 01M98Y320YWRV7NWKMAR3STDR8
created_at: 2026-12-13T21:39:06.840808491Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review (01M9RN5RE4GNM3V6KQYDKEYD8E). The propagation in `validate_context` (src/canonical.rs) no longer uses BTree collections or per-level sorting: `ItemId` now derives `Hash`; `invalid_comments` is a `HashSet`; a `HashMap` maps comment ID to source position, reply adjacency is a `Vec<Vec<usize>>` by position, and one breadth-first walk from the invalid comments records each comment's depth. Problems are then emitted by depth bucket, each bucket filled by scanning positions in source order, so the order is unchanged and nothing is comparison-sorted. Expected O(n); the comment now says "expected linear" and why.

Evidence (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt --check` and `cargo clippy --all-targets --all-features --locked -D warnings` clean; `--test canonical_foundation` 69 pass (includes the 20,000-deep level-order test, <1 s); `--test read_comments`, `--test discovery_rebuild` and `--test mutation_relationships` all pass (0 failed). No SSH-tier paths touched; no sandbox tests skipped by these targets. The broad fast tier was not rerun (it outlasts a run; the earlier note on two unrelated `--lib` failures stands, unchecked against main).

— implementer, implementer, Hopper
