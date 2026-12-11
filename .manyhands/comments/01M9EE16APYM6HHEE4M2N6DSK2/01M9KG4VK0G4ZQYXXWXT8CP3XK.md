---
id: 01M9KG4VK0G4ZQYXXWXT8CP3XK
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-11T21:29:05.690609819Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 5, 2026-12-11: Tasks 4 and 5 complete.

Task 4 (53c6474b..259c7bf3), the login in a run, test-first with a design checkpoint: a real-sandbox experiment through pasta and bubblewrap confirmed the token's hand-over (a private file in the worker's control folder, read and removed by launch, passed to bubblewrap through a pipe to --args right after --clearenv); the checkpoint review on the most capable model agreed and added three rows. Every read under logins/ opens without blocking; a missing or malformed login ends the run harness_failed before any stage; the shared Codex folder; the profile's variables; per-stream redaction of the run's login from its log. One fix round (a test helper's unsafe call replaced by the mkfifo command). Ruling T4-1: the host removes the hand-over file when the stage completes or is dropped, never right after the spawn.

Task 5 (e1a5c053..604a9172), rate limits, test-first: the host reads a rate limit only from the harness's own error event on a failed exit it did not cause, and reports RateLimited after packing out. The table was red first (8 RateLimited rows) and is green with 16 rows. One fix round: the matching code is expected dead off Linux, so the macOS and Windows lints pass (argued, not run).

Tests by exact name green, real-sandbox rows run under Devenv; static gates clean. Next: Task 6, factory login, with the owner's U-1 check at their terminal.