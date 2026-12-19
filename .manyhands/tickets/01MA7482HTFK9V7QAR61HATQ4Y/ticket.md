---
slug: vh-fzd2g
id: 01MA7482HTFK9V7QAR61HATQ4Y
title: 'Windows: answers show paths in verbatim form (\\?\C:\…)'
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Filed from Wave 08 Cycle 04 (vh-bj81s, `01MA4X8FVDZ4VH3KHZMAE4Q3Q6`) with the owner's go-ahead on 2026-12-19 (that Cycle's decision 18 and Known Limit L-2).

On Windows, Manyhands stores and reports repository and worktree paths in their canonical form, which `std::fs::canonicalize` gives as the verbatim form `\\?\C:\Users\…`. The JSON answers show it as is (for example `scope.repository` in Build run 50365398322: `"\\\\?\\C:\\Users\\runneradmin\\AppData\\Local\\Temp\\.tmpUtKE5T"`), `results.rs`'s `absolute_path_string` being a plain `to_str`, and so do the human output and, presumably, the desktop. The form is correct and the comparisons need it (Cycle 04's path-identity module), but people do not type or expect it.

Expected: answers and the desktop show a Windows path in its ordinary form (`C:\Users\…`) where that form names the same place (no verbatim-only features such as a path over `MAX_PATH` or a reserved name), while stored paths and comparisons keep the canonical form. Decide where the conversion lives (one function for display, used by the CLI's renderers and the desktop), and whether golden fixtures or schemas pin the verbatim form. Check with a Windows Build run (the owner approves each dispatch).
