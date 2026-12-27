---
id: 01M9KMFFSJGHYSZ1EP14577SJT
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-11T22:44:48.340799012Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 6, 2026-12-11: factory login is built (82250229..a3054513).

U-1, by the owner at their own terminal: claude setup-token ran to completion inside the login sandbox on the terminal device, and opencode auth login signed in to OpenAI by device code with no browser on this machine; Codex was skipped (decision 21: the owner uses OpenCode with ChatGPT and not the Codex harness; decision 2 stands and Cycle 08 measures how long a ChatGPT export lasts). The design checkpoint passed: the login sandbox keeps --new-session.

Then the library's sign_in and keep (a lock per harness, Codex's folder repaired, kept files written new and renamed) and the CLI verb factory login (Kind::UnlockingRead, the terminal device, the mode saved and restored, the login window for SIGINT, SIGTERM, SIGHUP and SIGTSTP, the reset sequences, the pasted token's markers removed), its schema, golden and taxonomy row (102 verbs). One fix round: a worker that opens logins/codex to others no longer blocks factory login (the folder is left to keep's repair), and test-only unsafe moved into the allowed files.

Tests by exact name green; static gates clean. Next: Task 7 (factory check's harness and login checks) and Task 8 (factory follow).