---
id: 01M9X5YBJ4VB0N26HCR9EV73XK
item_id: 01M9T45N96V5YN208S6W41DTYJ
created_at: 2026-12-15T15:43:26.155169922Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review: changes requested. Read AGENTS.md, the Factory mode procedure, ticket, all comments, branch history and main...HEAD diff, with particular attention to 30458233. Owner comment 01M9X5NEHPA5MY1P1YQZ9WQ38T explicitly approves the plain --confirm and exit-zero check proposals, resolving the earlier contract finding. Exclusive staging now preserves unrelated siblings, and replacement handles symlinks inside an installed skill.

Important / P2 — Finish classifying the destination skill root before walking it (src/skills.rs:163-179, state_of). files_under(&installed) runs before checking the root's type, and read_dir follows a root symlink. Consequently a regular file at dest/one returns NotADirectory, a dangling symlink there returns NotFound, and a symlink to a directory containing identical files is reported current and retained by install. The first two prevent refreshing the whole set; the third violates the approved copy-never-link installation and the drift guard accepts a linked installed copy. This is the remaining root-entry variant of the prior unsupported-entry finding. Inspect symlink_metadata's file_type first: existing non-directory entries, including symlinks, should be differs without traversing them; distinguish NotFound from other metadata failures. Keep walking only actual directories. Extend the existing regression with root file, dangling-link and directory-link cases, checking the link target remains untouched and the installed skill becomes a real directory.

Verification: ran an isolated reproducer importing the unchanged src/skills.rs via `devenv shell -- bash -c 'rustc --edition=2024 /tmp/opencode/vh-0vtgn-rereview.rs -o /tmp/opencode/vh-0vtgn-rereview && TMPDIR=/tmp/opencode /tmp/opencode/vh-0vtgn-rereview'`. It passed sibling-preservation and nested-link replacement assertions, then confirmed root regular file = NotADirectory, root dangling link = NotFound, and root directory link retained as current. All fixtures and reproducer files are outside the repository. Accepted the implementer's static-gate and targeted-test evidence; no previously green Cargo suite was rerun, no SSH/sandbox test needed or skipped. No work files changed.

Next: fix and cover destination-root classification, then return for review.

— reviewer, reviewer, Dijkstra