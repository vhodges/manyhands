---
id: 01M9QVZWRPKM7CHKVY8KH26WNE
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-13T14:13:03.926188786Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 1 done, 2026-12-13: the stable build. vh-v8ktz (01M9QRSTZ0WAXBS3GVBD8RDFZ2) fixed the flake's source filter (cbdee0e4, with named edit E-1, red then green) and pinned the flake in Devenv (cc034398; AGENTS.md bullet tightened in 42bf13ff after its independent review). The flake's manyhands-cli builds (2 min 48 s, licence notices included) to /nix/store/kk17nznyha9a1c6k5bbmcisvw74g6lvx-manyhands-cli-0.2.2, and the Devenv shell's manyhands-cli is that path; cargo check passed in the new shell. Design U-2 settled. The owner approved; ticket close merged it at ea5d85c0 (published); cbdee0e4 is reachable from main.

This branch merged main ea5d85c0 (ac99d0d7, merged not rebased); ledger section Setup, Task 1. Next: Task 2, the owner's checkout of main as deckhand and its Devenv shell.