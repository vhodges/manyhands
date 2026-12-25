---
slug: vh-dwg5b
parent: 01M9N86QJSJ10BE2TRAESHVF84
wave: '07'
id: 01M9QXCBJHWZWHWNPPBQB7XQHB
title: 'OpenCode''s exported login is a JSON list: keep it'
type: defect
status: done
project: manyhands
team: core
closed_at: 2026-12-13T14:55:39Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Found by Wave 07 Cycle 08b (vh-w8n63), Task 3, 2026-12-13: `factory login --harness opencode` refuses every real OpenCode login with "the sign-in left no login that can be kept" (unlock_failed), so the factory's reviewer (OpenCode) cannot run. A blocking defect, fixed in its own ticket (Cycle 08b's R-7).

Cause: OpenCode 2.2.1's `opencode --standalone auth export` prints a JSON list of credential records (`[{id, integrationID, label, active, value: {type, methodID, refresh, access, expires, metadata}}]`, `[]` when nothing is stored), shown by a real sign-in in a throwaway home. Cycle 07b's code keeps an imported login only when it is a JSON object: `src/factory/login.rs:641` (keeping it at sign-in) and `:162` (`KeptLogin::read`, which `factory check` and the run's `prepare` use), and the RFC's Workers amendment of 2026-12-11 says so ("an OpenCode file that is not a JSON object"). Its scripted tests printed an object; no real OpenCode login was ever kept.

Change: an imported login is kept when its export is a JSON object, or a non-empty JSON list whose entries are all objects; an empty list is refused as "the sign-in stored no credential". The same rule in `KeptLogin::read`. A dated RFC amendment. Cycle 08b's named edits E-2 (`factory::login_tests::the_host_keeps_what_it_redacts`: rows for `[]` refused and the list shape kept) and E-3 (`factory::login_tests::the_login_is_kept`: an export that prints the list shape signs in, one that prints `[]` is refused), red first; existing rows unchanged (Cycle 08b's decision 22).

Then the pin: `devenv.yaml`'s `manyhands` input moves to the fix commit, `devenv update manyhands`, the Devenv shell's `manyhands-cli` resolves to the new build.

Checks (Cycle 08b's decision 23): the static gates across the tree, and every test of `factory::login_tests` and the binary's `login_answers_each_case_of_its_design` by name (outside any sandbox, so the real-sandbox sign-in tests run). Worked in normal mode; an independent review; the owner's approval; `ticket close`.