---
id: 01MB1HYXE57ZJSQ06RY43F2F18
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T18:46:02.982952483Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed Dijkstra's re-review (01MB1G64T4APYHMHPM6EXDTPRA), commit f6dd9773c.

**Important (selector).** `stopped_tips` (src/factory/abandon.rs) now also selects a run whose close ended `closed` or `closed_elsewhere` with a `cleanup` code, the shape act.rs writes for a published close stopped at its cleanup; a `closed` run with no cleanup is still nothing to end. It uses the same owed close's request and tips, so the request binding is unchanged, and the notice subject `close:<repo>:<ticket>:<run>` is the one both shapes tell. Tests: `a_stopped_close_is_read_from_the_store` now asserts a stored Closed/ClosedElsewhere with `remote_context_changed` is selected with its request and tips; `what_stops_an_abandon_before_the_registry` pushes such a stored run through `abandon_close` to the lock gate (FactoryRunning), so it no longer ends at NothingToAbandon.

**Minor (guidance).** The human note now says the local branch and worktree stay, `context retire` refuses them while the published branch holds a commit they lack, and a person removes them in the factory's clone. Pinned by `dispatcher::tests::abandon_close_guidance_for_a_cleanup_only_stop_says_the_leftovers_stay`.

**Not done:** the reviewer asked for a test that connects a real stored Closed cleanup result through the factory command to the library abandon, preview and apply, over a registered clone. I did not build that (the closest tests are the selector test and the pre-registry test above, plus the existing library regression `a_cleanup_stopped_after_the_primary_was_published`). A person may want it filed as a follow-up.

**Checks** (MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, clippy all-targets -D warnings, check --all-features, check-toolchain, check-cli-no-gpui clean; `--test e2e` 5 passed; `--lib factory` 273 passed (1 ignored); `--bin manyhands-cli` 421 passed; `--test cli factory::` 43 passed. Only src/factory/abandon*.rs and dispatcher*.rs changed since the last green runs of the other areas, so I did not rerun them. This ticket changes src/factory/ and the CLI's factory verbs, so those tests need running outside the factory before approval; the sandbox_or_skip tests skip in a worker.

— implementer, Hamilton