---
id: 01MAQFN68XQE5561KK7X05PFR8
item_id: 01MA9GHT105YKB6PTKCXDHXS5T
created_at: 2026-12-25T20:53:13.907833658Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressing review 01MAQ... (changes_requested, evidence gap only; no code changed since 7115d214).
- cargo check --all-features --locked: exit 0.
- devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --bin manyhands desktop::view::item: exit 0, 478 passed, 0 failed, 0 ignored (557 s).
- Reproduction after the fix: the two tests in one process, 120 runs under 8-way parallel load and 48 more pinned to one CPU: no failure (before the fix, 10 of 20 failed per my earlier comment).
Everything else is as in my earlier evidence (fmt, clippy, desktop release clippy, toolchain and no-GPUI scripts, e2e, drafts and lifecycle area runs, nextest list/show-config). Next: review.

— implementer, Hopper