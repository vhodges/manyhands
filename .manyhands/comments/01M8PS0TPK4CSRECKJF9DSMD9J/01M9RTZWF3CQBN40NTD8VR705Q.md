---
id: 01M9RTZWF3CQBN40NTD8VR705Q
item_id: 01M8PS0TPK4CSRECKJF9DSMD9J
created_at: 2026-12-13T23:14:46.309476606Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA 8421e7d7 (main merged in already). Baseline, each alone on this checkout (debug, `--all-features`): `pull_request_failures` 72 s. `pull_request_outcomes` is not measured yet. The cost is the window: every `seen`, `shell.present` and `shell.label` draws a frame of the whole workspace, and a row does about 25 of them, three times (A, B, C).

Plan:
1. Production, no behavior change: `LifecycleDialog::ended` builds its buttons, lines, way-out guidance, link and NO_RECORD inline with elements. Split the decisions from the elements. A pure `EndedModel` (outcome lines, guidance, a `Vec` of button kinds with their IDs, the link actions, no_record, made-ready) is computed by `ended_model(id, envelope, &App)`. `ended` draws from it, and `repair_buttons`, `republish_buttons` and `ended_buttons` map button kinds to elements.
2. Tests, model tables: a new `outcome_model_tests.rs` holds the rows of `pull_request_rows` and `cleanup_rows` (the same `(name, Action, envelope, Want)` data, moved). One Shell is made for its Services and nothing is drawn per row: a dialog entity is built per row (A: preview held, so the plan is set from `details`; B: reopened, no preview; C: a resume's answer) and read through `stage`, `header` and `ended_model`. The no-data `recovery_required` rows (F7-16a to F7-39a), which depend on the held preview, become a table too.
3. Tests, windows kept, a few rows per path: Ask stage (6), one A row per path (close, new branch, withdraw, promote, cleanup) plus the same row through the model, so the wiring from model to elements is pinned, one B and one C, F7-28 and F7-34/34a (a refused prepare), stale (F7-5) for close and cleanup with the Prepare again click, blocked prepare and held (F7-3/4) one per path, F7-6 stops, the F7-7 replays (they already wait for the retry's own request by ID, nothing depends on speed), F7-18a resumes (host and conflict, one per path), F7-29 Republish…, and the link box's Open and Copy.
4. Every moved row is listed in a comment with where it went: model table, or window test.
Target to agree: the two replacements together under 45 s alone (about 35 window cases at about 1.2 s, plus tables at near zero).

Proof per acceptance item: the model tables fail if a row's expected `Seen` changes; the wiring test compares window `Seen` with the model's for one row per path; timing is read with `--exact` runs of each replacement. Checks at review-ready: static gates, the moved tests by exact name, the fast tier once.

— implementer, implementer, Hopper