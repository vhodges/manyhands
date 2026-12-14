---
id: 01M9NPA26GNCMCP48DZFTEJZM8
item_id: 01M91AMDW6D69V6X1Z3MVZVDBR
created_at: 2026-12-12T17:55:16.486088311Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 1 checkpoint, 2026-12-12: the design checkpoint failed, and the owner decided (decision 17) to withdraw `tun`.

With `--dev-bind-try /dev/net/tun` in the harness sandbox, a nested pasta starts, but the bubblewrap it starts cannot map its user namespace: `bwrap: setting up uid map: Operation not permitted`. Hand experiments showed the same inside every outer bubblewrap tried (with or without --cap-drop ALL, --cap-add ALL, --unshare-user or an outer pasta): inside bubblewrap no_new_privs holds, and pasta's command keeps only CAP_NET_BIND_SERVICE, CAP_NET_ADMIN and CAP_SYS_ADMIN. The real test factory::check_tests::the_sandbox_hides_the_host passes at top level and fails with that reason inside a box like the loop's (with /dev/net/tun) and one like the factory's harness sandbox. So no Manyhands sandbox that uses the network can start inside a worker's, and Cycle 07's record that the loop's box runs the sandbox tests is wrong.

Decision 17: `tun` is withdrawn (K-1, K-2, plan Tasks 1 and 2, and the named edits that served them); workers run tests with MANYHANDS_REQUIRE_SANDBOX=0, so the real-sandbox tests skip there and the run's evidence names them; a ticket that changes the factory's sandbox code has those tests run outside the factory before approval; AGENTS.md's loop sentence is corrected. Because the real-sandbox tests share one start check that starts both sandbox shapes, every real-sandbox test skips in a worker, not only the network-using ones.

Task 1's uncommitted work was reverted. The documents were amended in execution to revision 5 (Cycle document `d1289850`, design `450b8ea2`, plan `23b980b8`; not independently reviewed); the ledger records the experiments and the decision (`eb10a157`, `9eafdfca`). Next: Task 3 (the key's readiness and the hosts).