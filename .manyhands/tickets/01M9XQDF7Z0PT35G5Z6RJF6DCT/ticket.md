---
slug: vh-ry2xa
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9XQDF7Z0PT35G5Z6RJF6DCT
title: 'read_contract fails on main: the skills schema''s state enum is not pinned'
type: defect
status: done
closed_at: 2026-12-15T20:54:32Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
`--test read_contract` `published_enumerations_list_exactly_the_registered_values` fails on main since vh-0vtgn's merge (`bdc747dd`, 2026-12-15): it counts 205 published schema enumerations against 204 pinned. It passes at `6a7cb2a0`, the merge before. vh-0vtgn added `schemas/v1/skills.schema.json`, whose `skills.items.state` enum (`missing`, `current`, `differs`, null) is not pinned in the test's `contract_enumerations`; its implementer, reviewer and closer did not run the target. Found while resolving vh-zt1hj's park, whose merge of main fails the same test.

Fix: give `skills::State` an `ALL` constant, as the other pinned types have, and pin `skills.schema.json`'s `skills.items.state` to `State::ALL` in `contract_enumerations`. Worked by the agent in normal mode at the owner's word (2026-12-15). Tests: `--test read_contract` whole; the static gates.