---
id: 01MA7M8NPF4J13WGXF9B45M65V
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T17:05:56.053328608Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 5 done, 2026-12-19 (`0aeebbdb`): in Settings' managed repositories, a long path now shrinks and truncates at its start (keeping the folder name), so the Manage button stays visible and clickable (decision 4, R-12). New test `desktop::view::settings::repositories::manage_tests::manage_is_reachable_for_a_repository_under_a_long_path` failed before the change and passes after; settings 102, settings_sheet 14 and keyboard settings 6 pass; the desktop release lint is clean. Task review (Sonnet): approved. The macOS desktop failures are checked in Task 6's filtered run. Next: Task 6, macOS's single causes.