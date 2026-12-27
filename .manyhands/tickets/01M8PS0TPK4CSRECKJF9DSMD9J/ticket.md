---
slug: vh-dbkt0
deps:
- 01M87685PKX0TF007VW1MB1RGJ
queue: implementation
priority: 4
assignee: Vince Hodges <vince@imbas.ca>
id: 01M8PS0TPK4CSRECKJF9DSMD9J
title: Split the lifecycle dialog's canned-answer tests into model tables
type: techdebt
status: merge_ready
project: manyhands
closed_at: 2026-12-14T01:39:57Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
Two tests added by Wave 06 Cycle 06 (vh-p7st2) take much of the `manyhands` binary's test time: `desktop::view::lifecycle::outcome_canned_tests::pull_request_outcomes` about 337 s, and `pull_request_failures` 73 to 104 s, each run alone. Both are in `src/desktop/view/lifecycle/outcome_canned_tests.rs` (about 4,000 lines; the rows are built by `pull_request_rows` and `cleanup_rows`). Every row opens a window (`TestAppContext` and a `Shell`), drives the lifecycle dialog to a canned answer and reads what it shows (`seen`), so each row pays for a window's setup and the scheduler's turns. The fast tier runs them on every change, and AGENTS.md's Testing Strategy treats test time as a budget.

Proposal: split the rows by what they check. What an answer means is a function of the answer, the preview held and the lifecycle path: the stage, title, lines, guidance, buttons, link and sentence the dialog shows. Test it as a plain table against the model functions, one row per answer, with no window. Keep window tests only for what needs a window: a click that sends a request, the dialog opening and reopening, a replayed answer arriving, and the link box's Open and Copy, with a few rows per path rather than one per answer.

Done when: every row of the two tests is covered by a model table or by one of the remaining window tests, and the ticket lists where each row went, so that no assertion is lost; the two tests' replacements together take well under a minute alone (the target is to be agreed when the plan is written); no row depends on how fast a replayed answer arrives (the F7-7 replay rows of `pull_request_failures` failed under load in both whole runs at vh-p7st2's review-ready, and vh-p7st2's follow-on commit makes them wait for the answer); the moved tests are run by exact name and the fast tier once.

Found by vh-p7st2's final review (I-3) and proposed at its review-ready; the owner asked for this ticket on 2026-11-30. It depends on vh-p7st2, whose branch holds these tests until it merges.