---
id: 01M949CBBQV428X17MBNDFDKFW
item_id: 01M91AKXWABH7V40A19JQ0ZV8E
created_at: 2026-12-05T23:44:25.666530149Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, Wave 07 Cycle 02 (vh-s86v0), 2026-12-05. The Cycle document, design and plan are managed documents, each published at revision 4: Cycle document `01M94602PC8W2RY0SFA7R86HK8` (`155fcf8a`), design `01M94603H1QT04Y4W3KBEKBPCZ` (`7e9b20d5`), plan `01M94604BQ1RD3TZBA1HVTZFFN` (`278621a3`). All three are drafts awaiting the owner's approval.

Base: `origin/main` `bf58dbc1` merged into this ticket branch at `74912606` (merged, not rebased; pushed). Planning changed nothing under `src/` or `tests/`; no build or test was run.

Owner's decisions (2026-12-05), on the outline presented in chat: 1, chips for Queue, Priority, Assignee and Worker when present; 2, one choice per list filter; 3, the list's order stays (no priority sort or filter, a known limit); 4, priority is a checked text field; 5, the documents are managed documents.

Review rounds. Round 1, two independent reviews of revision 1: source and feasibility 1 Blocking, 6 Important, 9 Minor; contract and consistency 3 Blocking, 12 Important, 16 Minor. Round 2, a scoped re-review of revision 2 with an adversarial angle on the draft migration, the review and the save gate: 0 Blocking, 2 Important, 10 Minor. Round 3, a scoped re-review of revision 3's changes: 0 Blocking, 1 Important, 8 Minor. Each finding was checked against the source or its authority before it was applied. Revision 4's edits have not been independently reviewed.

What the reviews changed most: one priority parser in the library (`drafts::priority_of`), used by the draft export, the sheet's check and the save; a version 1 draft is migrated in memory at decode from its base's own source, so a draft written by an earlier build of a ticket that already had a queue restores without a false review (design R-2); the case where Cycle 04 lands first (Part I, Task 6b); tests for the restore and for the stale-edit review with the three fields; the conflict view names the five keys; the sheet's row is Worker since; a compile-only test edit outside the desktop (`src/repository/context_retirement/acceptance_tests.rs`); named edits E-1 to E-13.

Agreed with the Cycle 04 session (vh-r0fxr): whichever Cycle finds the other merged, at any of its checks, wires `RepositoryService::declared_queue_names` into the queue suggestions; the last check is immediately before each `ticket close`, after telling the other session, which holds its own check until that close is done. Cycle 02 does not touch `src/desktop/model/activity/`.

Open questions for the owner, the documents written to the recommended answers: 1, leave identities at `manyhands.invalid` out of assignee suggestions (yes); 2, the rulings for the owner's eye stand (R-4 a priority's one written form, R-6 comments' authors from the edited ticket, R-8 an invalid file value shown empty with a note, R-13 emptying such a field does not remove it); 3, the conflict view names the five keys in this Cycle (yes); 4, Task 0's further compile-only edits and version renumberings are applied and logged without a stop (yes).

Proposed execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the final review. Fast tier only; no SSH target. Nothing is authorized yet: implementation waits for the owner's approval of the documents, the named edits and the execution method.