---
id: 01M90R21CAS0EFHMJ7TBEJ6G0C
item_id: 01M90DGN5GWQ2Q4WH0PQQAT96V
created_at: 2026-12-04T14:41:46.426160427Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-04, at 04d28ed (branch published). Executed natively from the approved plan (01M90E660BDRMZXDS3RDJ0ZDYP).

Commits: 6088e70 Browse… for both key file fields with the notes and help line, and edit E-1 (sharing_and_keys_by_keyboard presses the public Browse… by keys and dismisses it); 52088e2 the .pub fill from the chosen private key, looked up off the UI thread; 43269dc fixes from the whole-branch review; 04d28ed edit E-2 (the eight Browse… constants added to settings_copy_uses_the_vocabulary's P18 table, rows only, no assertion changed).

Whole-branch review (fresh reviewer, Opus): 0 Critical, 2 Important, 6 Minor. Both Important fixed test-first in 43269dc: (1) each Browse… now carries its own accessible name on the button (the wrapper's label never reached the accessibility tree, so a screen reader heard two identical Browse… buttons), test each_browse_names_the_file_it_chooses; (2) typing in the private key field empties a public path the page filled itself and drops a pending look-up, so a hand-corrected private path is never imported with the previous key's public key, table row 3b. Ruling: (2) was fixed without an owner stop because it fills nothing from a typed path (the design's non-goal) and keeps the plan's no-mismatched-pair rule.

Deferred minors: no table row for a typed public path over a page fill; no test separating answer-time from choice-time decisions; submit_import leaves the not-text note, public_filled and a pending look-up; E-1 checks Tab reaches Browse…, not that it is the next stop after its field; the note and help line draw at text_sm inside a text_xs div (as the page's existing reason line), for the on-screen check; keys_tests.rs module doc does not mention browse.

Tests at each checkpoint. Task 1: keys::tests::browse:: (2) and sharing_and_keys_by_keyboard, red at compile then green. Task 2: public_sibling_appends_pub and choosing_a_private_key_fills_its_public_key_file, red (row 1 empty) then green. Fix pass: the two new red tests then green, all 28 keys-page tests green. Fast tier from AGENTS.md with --no-fail-fast on 52088e2: every integration target and manyhands-cli green; --lib 2029/2030 and --bin manyhands 2064/2069. Of those six, settings_copy_uses_the_vocabulary was real (fixed by E-2); the three known scheduler flakes, keys retry_of_a_protected_generation_asks_for_the_passphrase_again and the closure checkpoint test remote_primary_advance_from_context_synchronized_is_primary_advanced passed alone by exact name (the last 3/3; no src/repository change on this branch). The changed target rerun on 04d28ed: --bin manyhands 2067/2070, only the three known scheduler flakes. No SSH tier: desktop-only change.

Static gates on 04d28ed: cargo check --all-features, clippy --all-targets --all-features -D warnings, fmt --check all clean. git merge-tree against origin/main 54e47e5c: clean.

Waiting on the owner: the on-screen check on Linux Wayland (Settings, Sharing & keys, Use a key I already have…, Browse… for each field, the .pub fill from ~/.ssh, and the note and help line sizes), then review approval and ticket close.