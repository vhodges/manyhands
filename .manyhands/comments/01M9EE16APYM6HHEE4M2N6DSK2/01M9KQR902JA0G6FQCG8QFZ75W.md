---
id: 01M9KQR902JA0G6FQCG8QFZ75W
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-11T23:42:01.982192095Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 8, 2026-12-11: the code tasks are complete.

Task 7 (85bd30e8..61769229): factory check's harness:<name> and login:<name> checks after the 18 sandbox checks, ready meaning one usable harness, factory run's start check unchanged. One fix round: a trait dead off Linux gated.

Task 8 (8553af5b..8cffe2af): factory follow [--worker <name>]: the run chosen among runs of kind run, the log printed and followed once a second, Claude's stream-json rendered, every printed line cleared of control and format characters, an end when the run ends or when no dispatcher runs and the log has been still for 10 seconds; 103 verbs and 96 data roots. One fix round: a test's unsafe mkfifo replaced by the command, and the idle end at exactly 10 seconds.

Every task reviewed by a fresh reviewer on the most capable model; tests by exact name green; static gates clean after each. Tasks 5, 7 and 8 each needed a platform or unsafe fix that this machine cannot build for (macOS and Windows), so the final review sweeps the branch for both. Next: Task 9 (the RFC, CLI contract and PRD amendments), then Task 10 (the gates, the real run with the owner, the final review).