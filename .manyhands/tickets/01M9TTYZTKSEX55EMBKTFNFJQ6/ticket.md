---
slug: vh-h461k
queue: implementation
priority: 22
assignee: Vince Hodges <vince@imbas.ca>
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-14T18:31:15Z
id: 01M9TTYZTKSEX55EMBKTFNFJQ6
title: Factory mode's long-command rule cannot hold a command longer than the harness's foreground limit
type: defect
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
vh-fbm9z added to the implementer's step 6 in `.agents/skills/working-on-a-ticket/SKILL.md` (Factory mode): "Run any long command in the foreground with a timeout, never in the background: a background command that outlives the run is killed with nothing to show." Claude Code caps a foreground command at `BASH_MAX_TIMEOUT_MS`, 10 minutes by default, and the SSH targets step 6 requires at review_ready run far longer (`mutation_remote` took about 84 minutes outside the factory).

Seen on vh-d78af (Wave 07 Cycle 08b, finding J): run 80 started `cli_remote` in the foreground; at the cap Claude Code moved it to the background; the agent ended its turn to wait for the notification, the headless session ended, and the test was killed (632 s, nothing to show). Run 86 worked around the cap by running `cli_remote` in filtered chunks (164 of 167 cases) and could not run `mutation_remote`; the review sent it back for incomplete verification.

Already done outside the skill: the factory's `[harness.claude]` environment sets `BASH_MAX_TIMEOUT_MS = "10800000"` (3 hours) from the restart on 2026-12-14, so a Claude Code worker can run a command of up to 3 hours in the foreground with a timeout. The skill should not depend on that alone: another harness, or a factory without the setting, has its own cap.

Wanted: step 6 says how to run a command that may outlast the harness's foreground limit. Start it in the background with its output in a log file, then wait for it in the foreground with repeated waits each shorter than the limit (for example an until-loop on the log, with a timeout under the limit), and never end the turn while it runs: in factory mode the run ends with the turn, and the background command ends with it. A command that fits under the limit still runs in the foreground with a timeout. Keep "never start the whole fast tier or a whole SSH target between steps"; at review_ready the SSH targets the Development table selects run whole, and if the checks would outlast the run, step 7 stands (commit, comment, stay `implementing`).

Decided (owner, 2026-12-14): Option 1, the skill's step 6 only. Option 2, a line in AGENTS.md's "Factory workers" about this factory's 3-hour limit, is not taken.

Where: `.agents/skills/working-on-a-ticket/SKILL.md`, a project skill with no published copy under `skills/`. Text only; check by reading the diff, and `factory::project_tests::` still passes (it pins the "## Factory mode" heading).