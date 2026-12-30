---
id: 01MA7N1BH98JZ0VX11PZDYEVBS
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T17:19:25.393544842Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 6 done, 2026-12-19 (`7131b380`, `ae6150bf`): macOS's single causes. The conflict and resolve-sheet tests press `secondary-enter`; the terminal-mode test masks Darwin's `PENDIN`; the fake SSH agent's socket sits in a short directory; the `SIGXFSZ` partial-write test keeps its handler installed so a late signal cannot kill the child (fixed rather than gated, after review). Gates, for the owner's approval at review (decision 5): `retirement_quality_unicode_head_is_refused_under_branch_ref_lock` off macOS and Windows (case-folding file systems fold `manyhand\u{017f}` onto `manyhands`), and `mutation_remote`'s `c4_conflict_read_display_path` off Linux (its subject, file names other systems refuse, exists only there). All pass on Linux; the macOS-only code is checked by the macOS filtered run. Task review (Sonnet): two Important findings (a gated helper an ungated case uses; the `SIGXFSZ` gate), fixed in one round. Next: Task 7's known Windows items, while filtered run 50514040905 finishes.