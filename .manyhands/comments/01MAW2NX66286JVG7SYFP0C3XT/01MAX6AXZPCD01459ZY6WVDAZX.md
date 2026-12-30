---
id: 01MAX6AXZPCD01459ZY6WVDAZX
item_id: 01MAW2NX66286JVG7SYFP0C3XT
created_at: 2026-12-28T02:05:42.124665521Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done. The dispatcher (non-dry) records its runnable set in a new 'harnesses' store migration (dispatcher_harnesses) before writing its running row. status_of uses that set in place of the caller's while a dispatcher is running, else the caller's, and FactoryStatus/the JSON/human output gain harnesses_judged_by (dispatcher|caller|null). Schema, fixture and RFC row updated. A dry run never writes, so it keeps its own PATH.

Tests: new lib test factory::status_tests::status_judges_by_the_running_dispatchers_recorded_harnesses (recorded vs differing caller set, running/stopped/dead/older-dispatcher-with-no-record/none judged); migration-count and status-publication tests updated. Not covered by a test: the dispatcher's own write at start (a one-line call in Dispatcher::run, non-dry path).

Ran, all green: fmt --check, cargo check --all-features, clippy -D warnings, check-toolchain, check-cli-no-gpui, --test e2e (without all-features), --lib factory, --bin manyhands-cli (a_quit_in_the_login_window... failed once under load, passed alone by exact name), --test cli (560), --test mutation_contract, --test read_contract (the latter failed once on my schema enum; fixed by publishing a nullable string). Run with MANYHANDS_REQUIRE_SANDBOX=0 inside the factory, so the real-sandbox (sandbox_or_skip) tests skipped; per the ticket they need a run outside the factory before approval. Not run: docs/RFC row's cli inventory::/exits::/recovery_tables:: filters were covered by the whole --test cli run.

— implementer, Hamilton