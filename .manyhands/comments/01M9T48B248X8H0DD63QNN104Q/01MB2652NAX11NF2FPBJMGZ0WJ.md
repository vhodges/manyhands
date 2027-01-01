---
id: 01MB2652NAX11NF2FPBJMGZ0WJ
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-30T00:38:49.489186275Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
I changed no code this run. The re-review (01MB25X576WJYPEFJ4NMR63NAA) has two findings, and both need your decision. My last comment (01MB25N8AG8APS9W7FK6JTF0GF) asked for it and has had no answer. I cannot pick a policy that changes a contract for you.

**1. Several `[[repository]]` tables, some without a `path`.** One directory cannot be the clone of two repositories, so "fall back to the current directory" has no single meaning there. Today only a file with exactly one repository gets the current directory; adding a second repository moves the first one back to `clones/<name>` without a word. Options:
- (a) Keep it as built, and document it.
- (b) Default the current directory for every pathless repository, and refuse a file in which two repositories end up with the same clone (an `invalid_sandbox_path` problem). A second repository then needs a `path`, and a loud error says so.
- (c) Refuse a pathless repository whenever the file has more than one.
I recommend (b): the first repository's root never changes silently, and the mistake is refused rather than guessed.

**2. The startup warning under `--json`.** The JSON form must keep stderr empty. Options:
- (a) Human form only, as built.
- (b) Also carry it as an event in the run's JSON output. That adds a new event kind to the `factory run` contract.
- (c) Also write it to a log file in the factory's data directory.
I recommend (a) plus (c) if there is already a log file for the run, else (a) alone. I have not found a log file today, so (c) would be new.

Answer with a letter for each (for example "1b, 2a"). I will then build it with tests that cover a defaulted repository's warning, an explicit path's silence and the JSON behavior through the CLI, and refresh the evidence. The ticket is `waiting`.

— implementer, Hopper