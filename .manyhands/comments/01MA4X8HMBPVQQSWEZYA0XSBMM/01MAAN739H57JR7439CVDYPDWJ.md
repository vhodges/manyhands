---
id: 01MAAN739H57JR7439CVDYPDWJ
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T21:20:17.403327266Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 8 done (2026-12-20, `c565b235`, `c879fd98`): the chosen aim list is the regression profile's default filter on Windows and macOS (`platform = 'cfg(any(windows, target_os = "macos"))'`), 2,702 of 9,030 tests excluded there; Linux runs everything. Build gains a `whole` input (every test on Windows and macOS); a filtered run selects from every test (`--ignore-default-filter`). Checked on Linux with nextest's own listing (9,030; 2,702 excluded exactly as the check named; 6,328 kept under a Linux-platform copy) and actionlint. Task review: approved.

Next (Task 9, approved in advance, decision 9): Build `suite=regression`, `platforms=all`, for the Windows and macOS times with the set, and Build `suite=regression` on Windows with a filter naming one excluded test, which must run.