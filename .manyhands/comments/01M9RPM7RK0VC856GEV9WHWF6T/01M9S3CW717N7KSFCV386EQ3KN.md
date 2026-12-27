---
id: 01M9S3CW717N7KSFCV386EQ3KN
item_id: 01M9RPM7RK0VC856GEV9WHWF6T
created_at: 2026-12-14T01:41:40.394174284Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA c9fd85b5. No code or test changes.

Plan:
1. Build once through Devenv (`cargo test --no-run`) so the pieces time only the tests.
2. Run each of the 27 integration targets of the fast tier on its own, then the `--lib` pieces split by top-level module, each with `--skip repository::local_sync::`, one after another. Use `env MANYHANDS_REQUIRE_SANDBOX=0` and `--no-fail-fast`. Time each piece.
3. Rerun each failing test alone once.
4. Count `sandbox_or_skip` skips and read `factory::stage_tests::the_probe_sees_the_host`.
5. Report in a comment, set `review_ready`.

Acceptance: the report comment lists per piece command, duration and result; failures with first panic line and solo rerun; the skip count; the probe result.

— implementer, implementer, Hopper
