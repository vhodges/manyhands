---
id: 01MAYQSSVEMYDHDSHPMTT2TVQY
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T16:30:09.56505174Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed reviewer Dijkstra's two Important findings (comment 01MAYN9PDQXCNM56AFN5EGNV5G); fix commit on the branch: "fix: pause the harness a run started with, and read OpenCode's provider.auth type".

1. Attribution: the refusal now carries the harness the run was started with. A new WorkerRun::refused_harness (default None) answers it: the sandbox run returns its request's harness once it ended LoginRefused, and the test host and HookedRun likewise. rails::ends takes it as a parameter (None from every other caller), and harness_of, which read today's serving set and fell back to served.first(), is deleted. So a paused source, a definition that changed in flight, or an agent no longer served cannot move the pause to another harness. Regression: rails_tests a_refusal_names_the_harness_the_host_ran (host reports opencode while the agent is served on claude: the refusal and the one notice are opencode's), run inside the_rails table.

2. provider.auth: OpenCode's error event type is read by the login rule only (RateLimit.by_type, ErrorEvent::error_type); the pattern ^provider\.auth$ is added to OpenCode's login_refused_patterns, whatever the message says. Rate-limit matching is unchanged. harness_tests the_built_ins_tell_a_refused_login gains provider.auth with the message "Credentials expired" (true) and a provider.overloaded control with the same message (false).

Evidence, run in the worktree through Devenv with MANYHANDS_REQUIRE_SANDBOX=0 after the fix: cargo fmt --check, cargo check --all-features --locked, cargo clippy --all-targets --all-features --locked -D warnings, scripts/check-toolchain.sh, scripts/check-cli-no-gpui.sh: all pass. cargo test --all-features --locked --lib factory: 268 passed, 0 failed, 1 ignored (the real-sandbox sandbox_or_skip tests, including factory::host_tests, skip in the factory sandbox). cargo test --all-features --locked --test cli factory::: 41 passed. cargo test --locked --test e2e: 5 passed. Main has not moved since the last merge.

Still owed outside the factory, as before: the real-sandbox run of src/factory and the CLI factory verbs (host_tests a_rate_limit_ends_the_run covers the real host's LoginRefused; its end value is unchanged), and the branch's CI run before merge_approved.

Next: re-review.

— implementer, Hopper