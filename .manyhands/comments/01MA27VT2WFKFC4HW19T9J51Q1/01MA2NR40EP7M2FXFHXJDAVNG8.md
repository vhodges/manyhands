---
id: 01MA2NR40EP7M2FXFHXJDAVNG8
item_id: 01MA27VT2WFKFC4HW19T9J51Q1
created_at: 2026-12-17T18:55:33.440428473Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Task 1 done (commit below). U-1: libtest works; the server runs under libtest's threads with the signal guard, no fallback needed.

Test run: `golden_path::the_golden_path` (step 1 only: `Checkout::git`, `onboard_fresh`, `repo inspect`), `--exact`: `1 passed`, `finished in 2.11s`. Static gates (fmt --check, check, clippy -D warnings, whole tree): pass.

Departure noted: `Checkout::call` appends `--repo <root>` (not for `key`) and `--json --non-interactive` after the verb, as the existing `checked` helper does, rather than in front. Not a behavior change.

— implementer, Hopper
