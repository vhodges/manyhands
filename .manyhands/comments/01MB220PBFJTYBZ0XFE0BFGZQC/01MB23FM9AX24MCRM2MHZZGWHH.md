---
id: 01MB23FM9AX24MCRM2MHZZGWHH
item_id: 01MB220PBFJTYBZ0XFE0BFGZQC
created_at: 2026-12-29T23:52:02.42297744Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Start comment omitted: the ticket was already `implementing` when this run began.

**Rule chosen.** A document context's source scan drops the problem of a file that does not parse when that file is byte-identical to the same path in the commit where the branch left the primary's history (merge-base of the context's HEAD and the primary's HEAD). Such a file is inherited, not the item's: the primary's copy has the same problem and the primary context reports it. A parse failure of a file the context added or changed stays kept (its ID cannot be told, so it may be the item's own), so a broken own copy, two files with the item's ID (both parse, duplicate fails validation) and a context that once held the item (`ever_held_item`) are unchanged. Why this rule and not "ignore all unparsed files": an unparsed file that the branch wrote may be the item's own broken file, and hiding it would say the item was never saved when a broken copy exists. Code: `fork_point_tree`, `file_unchanged_since_fork`, `AuthoringScan` in `src/repository/discovery.rs`.

**Item 4.** The kindless invalid context (discovery.rs about 6654, row "an authoring branch without its item") needs no change: it has no files. Tickets read one file under their own directory, so the inherited-file problem does not reach them (the ticket's case 4).

**Tests.** New table-driven unit test `a_context_made_for_an_item_not_saved_yet_reads_as_no_entry_whatever_the_primary_holds` (rows: no other file, plain file, plain + managed missing field, own broken file, two files with the ID, a new unparsed file, once held). It asserts the observation's `item_kind` (none = no entry, `item_not_found`) and, for kindless rows, that the context's own problem is the only one. I did not add a `show_item` call to it: that needs a registered, indexed repository, and the kindless answer is what the read layer already turns into `item_not_found` (read_items' tests pass). `a_new_item_read_then_missing_shows_not_found` renamed `a_new_item_read_then_missing_shows_recovery` and now asserts the `item-recovery` view (RECOVERY text) and that the draft no longer stands in.

**Run (all under `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0`, all green unless noted):**
- `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings` (stands in for check), `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, desktop release lint `cargo clippy --locked --features desktop --bin manyhands -- -D warnings`.
- `cargo test --locked --test e2e`: 5 passed.
- `--lib repository::discovery`: 64 passed. `--lib repository::read`: 97 passed.
- `--test discovery_rebuild`: 79 passed, 1 failed on the whole-target run (`corrupt_rebuild_replays_the_original_id_after_explicit_git_or_cache_lease_release`, a child process exited non-zero under load); rerun by exact name: passed.
- `read_items` 104, `read_status` 31, `read_repository` 38, `read_contract` 76, `read_boundary` 20, `read_relationships` 19, `read_comments` 24, `read_credentials` 25 passed; `read_characterization` is ignored.
- `--bin manyhands desktop::view::create`: 19 passed; `desktop::view::editing_privacy_tests`: 3 passed, including `sentinels_reach_no_surface_through_create_move_and_repair`; `a_new_item_read_then_missing_shows_recovery` passed.
- Not run: `mutation_*` targets (no `src/repository/mutation/` change); the `never_held` grep finds only unrelated `context_never_held` helpers in ticket_closure tests, which do not pin the `invalid` answer.

Next: the person who sets `merge_approved` checks the branch's CI run.

— implementer, Hamilton