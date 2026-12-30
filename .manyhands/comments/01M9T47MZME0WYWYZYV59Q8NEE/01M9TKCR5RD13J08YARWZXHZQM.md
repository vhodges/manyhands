---
id: 01M9TKCR5RD13J08YARWZXHZQM
item_id: 01M9T47MZME0WYWYZYV59Q8NEE
created_at: 2026-12-14T15:40:27.986417579Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (resuming after the fix was written; base a450d460's parent 44bdfc88). Plan: 1. test: a stop with a run in flight ends the dispatcher once the last run's end is carried, not at the next tick (run_tests, `a_stop_ends_with_the_last_run` in the `the_tick_with_runs` table), shown failing first. 2. fix in `Dispatcher::run`: a drain with no run at `running` after a tick exits before the wait. 3. RFC amendment (stop paragraph) and both copies of the manyhands-factory skill: exit at once, a stopped run keeps its ticket (options 1 and 4).

— implementer, implementer, Hopper