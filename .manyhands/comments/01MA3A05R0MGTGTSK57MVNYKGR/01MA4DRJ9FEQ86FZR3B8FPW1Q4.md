---
id: 01MA4DRJ9FEQ86FZR3B8FPW1Q4
item_id: 01MA3A05R0MGTGTSK57MVNYKGR
created_at: 2026-12-18T11:14:33.634276292Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Folded into Wave 08 Cycle 03 (vh-necew, `01M6RAA5FF2FN3M52QS8TW409W`) by the owner's decision on 2026-12-18 (Cycle 03 decision 14), so that Windows' Build regression run tests something.

The fix is on vh-necew's branch, commit `1e70e953`: retire_tests.rs and quit_tests.rs import FolderMode and superuser in their own #[cfg(unix)] use, as their tests already are; polling_privacy_tests, whose one test needs a read-only drafts folder (a Unix mode), is mounted only on Unix. Linux is unchanged (the static gates pass). Whether other Windows errors hid behind these three is checked by Cycle 03's Build run on Windows (Task 7).

This ticket closes after Cycle 03 merges and that run shows the desktop tests compile on Windows.