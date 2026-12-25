---
id: 01M9RN5RE4GNM3V6KQYDKEYD8E
item_id: 01M98Y320YWRV7NWKMAR3STDR8
created_at: 2026-12-13T21:33:26.34076635Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...HEAD (implementation 53bdfc7c and regression 88a56604), the ticket acceptance, surrounding validation/cycle/duplicate handling, and implementer evidence in 01M9R56SE0W8FQVKNVZFXY25A6. The outward walk removes the repeated whole-chain scans; unique comment IDs and one parent per comment make the frontier walk sound, and sorting source positions preserves the previous round-by-round diagnostic order. No work files changed.

Important — src/canonical.rs:785-800: the ticket explicitly expects linear-time invalidity propagation, but this implementation is O(n log n), including for a deep chain. Building/looking up the BTreeMap and querying/updating the BTreeSet cost logarithmic time per comment; sorting each frontier additionally costs O(k log k) for a level of k replies. The comment at lines 782-783 incorrectly concludes linear time from visiting each comment once. The implementer's note acknowledges sorting but omits the tree-operation cost. Please make propagation linear (expected O(n) hashing/indexed adjacency and visited state are one option). Preserve diagnostic order without comparison-sorting frontiers, for example by recording propagation depth, then scanning comments in source order into depth buckets and emitting those buckets. Existing unrelated BTree-based validation stages need not be rewritten; this finding concerns the propagation replacement and its stated complexity.

Verification: no tests rerun. Per AGENTS.md reviewer policy, I inspected the existing evidence rather than repeat green tests: all three static gates and canonical_foundation (69), read_comments (80), discovery_rebuild (28), mutation_relationships (24) reportedly passed. The reported incomplete broad fast-tier run and unrelated unit failures are not treated as passes, but that broad run is not required for this ticket's targeted gate. No sandbox tests were run or skipped by this review. The complexity finding follows directly from the collection operations, not a timing-dependent test.

Next: implementer addresses the linear-time acceptance gap, corrects the complexity claim, and records targeted verification before re-review. Setting changes_requested.

— reviewer, reviewer, Dijkstra