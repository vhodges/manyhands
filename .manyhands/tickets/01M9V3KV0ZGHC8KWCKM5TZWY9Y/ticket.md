---
slug: vh-c8nt0
queue: implementation
priority: 24
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9V3KV0ZGHC8KWCKM5TZWY9Y
title: Three test targets inline the hand-off failure trigger
type: techdebt
status: done
closed_at: 2026-12-15T12:47:03Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
From vh-d78af (its follow-up). `FAIL_HAND_OFF` is now in `tests/support/remote_world.rs`, but `tests/mutation_remote.rs`, `tests/mutation_remote/merging.rs` and `tests/remote_synchronization.rs` still inline the same trigger SQL. Use the shared constant. Test-only; the changed targets are SSH targets, run whole at review_ready (they now fit in a worker).

Queued (owner, 2026-12-14).