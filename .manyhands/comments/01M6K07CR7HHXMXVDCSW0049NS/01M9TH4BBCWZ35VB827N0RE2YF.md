---
id: 01M9TH4BBCWZ35VB827N0RE2YF
item_id: 01M6K07CR7HHXMXVDCSW0049NS
created_at: 2026-12-14T15:00:58.76535761Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checked on main (`e62a5aa1`), 2026-12-14: fixed by `471ca18a` (2026-11-04, Wave 03 D5 L3, decision 11). The stage that `document promote`, `ticket close`, `ticket withdraw-closure` and context cleanup report before their run is now `observing` (`src/repository/mutation/command.rs`, `stage`); a run that does connect reports `connecting` itself, from its context child.

The acceptance's goldens exist: `tests/fixtures/cli_v1/document_promote_local_only_text.txt` (accepted, observing, integrating, cleaning_up) and `tests/fixtures/cli_v1/ticket_close_local_only_text.txt` (accepted, observing, recording, integrating, cleaning_up), with no `connecting`, checked by `local_only_completion_in_text_says_what_is_pending` in `tests/cli/lifecycle.rs`. The `cli` target passed in S-4's fast-tier run inside the factory (vh-k5y25, run 40).

Closed as fixed, with the owner's OK.