---
id: 01M9KVQK1DE6GC2HK6Q5DF8YFT
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-12T00:51:34.722774827Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
The real harness run (K-12), 2026-12-11: one real Claude Code run on a test ticket in a scratch repository, through the factory.

Setup: a bare scratch repository on this machine reached over ssh://vhodges@localhost, a data directory and a factory directory of their own (the owner's registry, keys and factory untouched), the factory's own ed25519 key with its authorized_keys line restricted to git-shell, an agent `implementer` on the built-in claude harness (model sonnet), a ticket in its queue. The owner approved the host and the CI rule in factory setup, signed Claude in with factory login --harness claude, and approved the definitions.

factory check: the 18 sandbox checks ok; harness:claude ok, login:claude ok (kept 0 days ago); harness:codex and harness:opencode ok, their logins missing.

factory run --once: run 1 (worker Ada) began 00:50:14 UTC and ended 00:50:32, exited:0, outcome published. On the remote's ticket branch: the worker record, Ada's commit cf49e93 "Add HELLO.md" (the one line "Hello from the factory."), Ada's checkpoint moving the ticket to review_ready, then the let-go; main unchanged. factory follow rendered the run's log, whose last lines read: "The ticket is saved as review_ready, and the save answered code: ok." and "result: success". The kept token appears 0 times in the 26 KB log.

Shown by the run: claude -p with CLAUDE_CODE_OAUTH_TOKEN and an empty home ran without a prompt (U-5); the SSH transport works through a git-shell forced command (U-7). Found by it, for the final review: the token prompt is easy to mistake for the sign-in code (the owner pasted the code first; the form check refused it); the human text of unlock_failed names a key; Claude's stream-json carries a rate_limit_event line that factory follow shows raw (also a lead for Cycle 08's rate-limit work).

The scratch repository, directories, key and authorized_keys line are removed after review-ready, with the owner's agreement.