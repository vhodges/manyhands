---
id: 01M9QYGK1ENPFX41ATC18P0EGC
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-13T14:57:08.352772818Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 3 checkpoint, 2026-12-13. factory.toml written by the agent after the owner's OK (decision 17), workers Hopper (implementer), Dijkstra (reviewer), Lovelace (closer); nix_daemon reads ok because the daemon does not trust deckhand. factory setup --key: key 01M9QX8ZYPP5EX1HHRNX63NYYQ selected, the clone made by the owner, host and CI rule approved, repository ready. The four definition files approved by the owner with --digest, each digest checked against the BLAKE3 of the file on main. factory check: ready; key ok; login:claude ok; definitions:manyhands served by implementer and closer, the reviewer paused until OpenCode is signed in. Evidence: task3-factory.toml, task3-factory-approve-list.json.

F-1, found and fixed: every real OpenCode login was refused, since OpenCode 2.2.1's auth export is a JSON list of credential records and the factory kept only a JSON object (Cycle 07b's code; root cause traced with a real sign-in in a throwaway home). Fixed by vh-dwg5b (01M9QXCBJHWZWHWNPPBQB7XQHB): fix 19fe891d with named edits E-2 and E-3 (decision 22) and a dated RFC amendment; tests by name and the static gates (decision 23); independent review clean; closed at 4790b8fb with the pin moved to 19fe891d. Decision 24: the factory starts once OpenCode is signed in.

This branch merged main 4790b8fb (f32992d1). Next: the owner pulls deckhand's checkout, re-enters its devenv shell and runs factory login --harness opencode; then Task 4.