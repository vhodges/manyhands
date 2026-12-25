---
id: 01M9QW8D23JRGW8QPAD4WS0C9K
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-13T14:17:42.599553479Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 2 done, 2026-12-13: deckhand's checkout of main (ea5d85c0) at ~/manyhands, in tmux session `factory`; its first devenv shell took under a minute (design U-1 settled). In that shell manyhands-cli is the pinned build (/nix/store/kk17nznyha9a1c6k5bbmcisvw74g6lvx-manyhands-cli-0.2.2), Claude Code 2.1.291, OpenCode 2.2.1, and bwrap, pasta, ip and devenv all resolve under /nix/store. factory check before setup: every sandbox row and probe ok, harness:claude and harness:opencode ok (design U-5 settled), logins missing, key skipped; ready false, as expected before setup. Ledger section Setup, Task 2; evidence task2-factory-check-before-setup.json. Next: Task 3, factory.toml, setup, logins and approval.