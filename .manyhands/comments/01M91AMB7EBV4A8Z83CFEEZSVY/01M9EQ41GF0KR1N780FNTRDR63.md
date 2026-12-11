---
id: 01M9EQ41GF0KR1N780FNTRDR63
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-10T00:55:03.090867267Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 06c (vh-0z35y), whose documents the owner approved on 2026-12-09 (its decision 8): docs/Cycles/wave-07-cycle-06c-closing-notices-and-rails.md (01M9EESP3AJB4BPG6EDZWS4T8D) and its design and plan. Nothing has landed yet; names are as planned.

Its obligations on Cycle 07, as the two planning sessions agreed:
1. Ending a run. 06c defines WorkerRun::end(&mut self, grace: Duration): SIGTERM, then SIGKILL once grace has passed, never blocking; the host then packs out as after any run, and finished() reports the end; ending a run that has ended does nothing. If 06c lands first, Cycle 07's host implements the trait method. If Cycle 07 lands first, its run carries an inherent end with that behavior, and 06c's merge adds the trait implementation that calls it.
2. factory run's host and its flags. Cycle 07 gives factory run its host through Dispatcher::with_host and makes --once and --until-idle available, rewriting their messages (06c leaves them naming Cycle 07) and their pinned tests, if 06c has landed by then; otherwise whichever of the two lands second does it.
3. Host failures. Cycle 07's host reports a failure to prepare or start a run with the existing HostFailure codes; 06c's backoff after two such failures in a row reads them.

Also: 06c adds run_timeout_minutes, max_runs and rate_limit_backoff_minutes to src/factory/config.rs and changes WorkerRun and RunEnd in src/factory/worker.rs; whichever of 06c and 07 lands second merges those files.