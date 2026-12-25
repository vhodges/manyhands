---
id: 01M9ZF2NGCG2WD48YWGXTP18KD
item_id: 01M4EHGE9TMR99VYZC184J9XEC
created_at: 2026-12-16T13:01:33.206919759Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Closed as superseded (owner, 2026-12-16). vh-nm6hs (`01M96RNMVGCTGS9SNQDJ15F9ZM`, closed 2026-12-07, merged `fc563743`) raised `MAX_MANAGED_DIRECTORY_ENTRIES` and `MAX_DOCUMENT_DIRECTORY_ENTRIES` from 1,024 to 100,000 and kept the depth bounds. That meets this ticket's acceptance criteria: 2,000 comments and 1,000 tickets (about 2,000 entries) are well inside the bound, and traversal is still bounded. Its tests check that 1,025 entries read complete and prepare a worktree, and that 100,001 are refused. Main now holds 1,352 comment entries and 132 tickets, past the old cap.

Left as it was: the counting itself. Comments still share one count for the whole repository and tickets still count twice, so the bound is about 100,000 comments or 50,000 tickets in all rather than per directory. The owner chose the raised bound over per-directory counting (vh-nm6hs decision 1). The marker scan's overflow outside the canonical paths, reported as `source_unreadable`, is vh-5gfee (`01M9923FEDKYBMK6P0R7W4KZRH`), which drops that scan and adds configurable document roots.