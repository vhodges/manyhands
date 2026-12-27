---
id: 01M9NX2ZNKY8V8ZETEE5WWH3WC
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-12T19:53:45.914956313Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Factory account ready, 2026-12-12 (Cycle 08's decision 2): the owner has created the unprivileged account `deckhand` on the planning machine (defiant), with its own SSH key added on GitHub. Checked read-only from this machine: uid 1002, home /home/deckhand (mode 0700), and not in Nix's trusted-users (`root vhodges` in /etc/nix/nix.conf), so `nix_daemon = true` passes factory check's trust check under that account.

For this Cycle's planning: the factory directory, factory.toml, the harness logins and `factory setup --key` (with the key deckhand uses on GitHub) live under that account; how the key reaches GitHub (the account's own key versus a deploy key) decides which repositories the factory can publish to, and the hub's second repository needs the same access.