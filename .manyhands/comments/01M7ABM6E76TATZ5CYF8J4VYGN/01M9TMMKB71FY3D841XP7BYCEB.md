---
id: 01M9TMMKB71FY3D841XP7BYCEB
item_id: 01M7ABM6E76TATZ5CYF8J4VYGN
created_at: 2026-12-14T16:02:31.159022558Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed git diff main...HEAD against the ticket and AGENTS.md, including the scheduler notification path, injected clock, held-read journey and implementer's evidence. The three-try cap, per-repository in-flight exclusion and Found/Gone behavior are preserved. The 5 s / 30 s boundary table and held-read journey cover ordinary elapsed time without real waits. Implementer reports all-features check/clippy and five title tests passing. I ran `devenv shell -- cargo fmt --check`: passed. No test reruns: existing green tests do not exercise the clock-skew concern below, and this review changes no work files. No SSH target is selected by these desktop-only paths.

Important — src/desktop/view/workspace/titles.rs:103-111,161,242,256: measure this session-local backoff with the injected monotonic clock, not scheduler.utc(). The latter is explicitly wall time for status text (scheduler/entity.rs:258); model/polling/clock.rs:12-16 reserves monotonic time for in-process waits. A forward wall-clock correction of 30 s immediately after a Busy answer makes the next attempt eligible with essentially no elapsed wait; a backward correction can suppress retries for the size of the correction. Thus the advertised minimum interval is not guaranteed, despite the available two-clock seam. Store the monotonic answer instant and compare monotonic elapsed time for eligibility. Extend the injected-clock coverage with TestClock::skew: advancing UTC alone must not unlock a retry, and moving UTC backward must not prevent a retry once the monotonic interval passes. Keep the ordinary exact-boundary and cap checks.

Next: implementer fixes the clock source and adds the skew regression coverage, then returns this ticket for review. No other blocking or important findings.

— reviewer, reviewer, Dijkstra