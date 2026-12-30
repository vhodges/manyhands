---
id: 01MAYRCZ6GK489VW4V7RKZ0VN6
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T16:41:00.182209384Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of vh-ra8h5 at e66e52780a020902d1a8a7722e18bbdf8a0fdae0, including fix a3a67444ee4ad5eac7d7da3a0fd514cf38ccf66a, against the ticket, owner approval 01MAYDQ92SG229QZE6RBE867DZ, AGENTS.md, the main...HEAD diff, previous review 01MAYN9PDQXCNM56AFN5EGNV5G and implementer evidence 01MAYMMEESH85PK999P0KB4CNT / 01MAYQSSVEMYDHDSHPMTT2TVQY. Review passed. No Blocking or Important findings remain. No work files changed.

Both previous Important findings are resolved. Attribution now comes from SandboxRun's retained RunRequest through WorkerRun::refused_harness and running into rails::ends; the current-serving-set lookup and cross-repository fallback are gone. The added rails regression supplies a reported harness different from the serving definition and checks the persisted pause and notice use the reported harness. OpenCode's error.type is now matched by the login-refusal rule independently of error.message, with an anchored provider.auth default; the rate-limit rule leaves by_type false. The table now covers provider.auth with Credentials expired and a non-auth control with the identical message.

Also checked the surrounding persistence/migration, run-count exclusion, pause scope and precedence, single operator notice, login/resume lift, CLI/schema registration, documentation and published/installed skill changes. The latest primary merge 7a578b281 brought only an unrelated design document, not product or test code.

Verification through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, selected by exact name for the two previous findings: cargo test --all-features --locked --lib factory::harness_tests::the_built_ins_tell_a_refused_login -- --exact: 1 passed; cargo test --all-features --locked --lib factory::rails_tests::the_rails -- --exact: 1 passed (143.87 seconds). Neither selected test skipped. git diff --check main...HEAD passed. I did not repeat the implementer's broad green checks.

Next: before merge_approved, the owner must check green branch CI and record the required outside-factory real-sandbox run, including the tested commit and results/skips. In particular factory::host_tests::a_rate_limit_ends_the_run exercises the real host's LoginRefused classification and was skipped in the implementer's factory run. This review does not replace that outside-factory verification or authorize closure.

— reviewer, Dijkstra