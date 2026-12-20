---
id: 01MA8THVYBHD07S90KY83J53BS
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-20T04:15:03.492333141Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Windows checks at `2445ef27` (owner-approved): Build `suite=ci` 50575378301 green, Lint clean and the end-to-end journeys passing, so the lint work (vh-g2tw6 on Windows, vh-fq505 on macOS since 50566524782) holds; the filtered run 50575380637 passed all 10 key-store tests, the regression test and the nine CLI key verbs (decision 22). Task 11's `suite=regression platforms=all` (50577753475, owner-approved) is running.

Task 12's local gates at `2445ef27`, with the factory stopped: the static gates, the end-to-end journeys and the desktop release lint pass; `git merge-tree` against main is clean (main unchanged). Run A (`core.autocrlf=true`): 9,028 tests, 16 failures, all among vh-w0nd1's 24 (the other eight now pass), none outside the factory. Run B (`TMPDIR` through a symlink): 9,028 of 9,028. Next: the whole-branch review, then the review-ready comment once Task 11's run is in.