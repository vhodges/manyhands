---
id: 01MASX8WMX24C8KNK6SKYHNWBK
item_id: 01M4PB82G07RZSQMNJZN672S3W
created_at: 2026-12-26T19:29:44.519086095Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Answers the reviewer's second note (01MASVVJM1GAEQJJZZD2AWWYR3): the area filters AGENTS.md selects for src/repository/mutation/execute.rs. No code changed since the last review (HEAD 716552005), so the local CI tier and the other area targets from my previous comment stand.

Run through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, each filter in turn: `--test mutation_remote a_resume_`: 18 SSH cases passed. `--test mutation_remote c5_cancel_`: 99 SSH cases passed. `--test cli_remote interruption`: 46 SSH cases passed. No failures; the SSH harness cases do not use the Manyhands sandbox, and none were reported skipped.

Not done, proposed follow-up: what `index_unavailable` offers when a rebuild itself fails still lists `index.rebuild`. The domain's own `rebuild_repository` still tests only an index known to be degraded. The branch's CI run is for the person who sets merge_approved to check after the dispatcher publishes it.

— implementer, Hopper