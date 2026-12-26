---
id: 01MAR5PPP1H3XSYK2QFE0FWTZG
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T03:18:30.564958458Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Item by item:

Done, each with a test (all names under `desktop::` in `--bin manyhands`, except the first):
- `save_ticket` with a document target refuses before provisioning a context: `repository::ticket_guard::tests::save_ticket_with_document_target_provisions_nothing` (also removed the now-dead later check).
- Replace after `host_replacement_required`: a Replace button in the confirm dialog turns the approval into the `host.replace` and prepares it in place. `approving_a_pinned_host_shows_both_pins` now clicks Replace and checks the replacement preview.
- "From:" with no email: the identity shows "No email is set" and keeps the From line. `an_identity_without_an_email_says_so`; `email_line` added to the settings copy table. Note: the library only reports an identity with no email as source `none`, so the line reads "From: none".
- A conforming comment's own problems are shown under its header: `a_comment_with_a_problem_of_its_own_shows_it`.
- One Refresh on `item_not_found` (the item's; comments, dependents and children say why but offer none): extended `a_deleted_item_shows_item_not_found_with_refresh`.
- Dependencies group says why it has no names when the dependents read fails or stays busy: `dependencies_say_why_they_have_no_names_when_the_dependents_read_failed`.
- "Keeping mine"/"Taking theirs" are now "Chosen: mine"/"Chosen: theirs" (the resolve sheet's word); `review_tests` updated.
- Host recovery during a connecting check: checked, nothing is lost. `choose` drops the running check of the other repository, so the recovery's own check starts; the skip applies only to the same repository. Pinned by `a_recovery_for_another_repository_while_connecting_still_checks_its_host`.
- Lifecycle locks: the key is now made from the path by one total function (`stamp::repo_key`, `to_string_lossy`, as the repository list makes its keys) at every path-bearing site, so a non-UTF-8 root still locks: `a_root_that_is_not_utf8_still_locks_its_lifecycle`. Deviation from "key by path": the lock's rows, modes and records are all keyed by the `RepoKey` string, so a `PathBuf` key alone would not have matched them; re-keying the whole operations model by path is a larger change, not done here.
- `local_time`: `tzset` runs once, before the app's threads (`desktop::run`) and again guarded in `local_offset`; the offset code is narrowed to targets with `tm_gmtoff` (Linux, Android, macOS, iOS, the BSDs), with the UTC fallback elsewhere; `the_expiry_is_shown_at_the_offset_of_the_zone` runs a child process under `TZ=XYZ-5:30` and `TZ=ABC3` and checks the shown time, so a wrong or missing offset fails it. Comment times use the same `local_offset`.
- `build_tree` is linear: folders indexed by path (first entry wins, as before) and grouped by holder. `a_large_tree_keeps_its_nesting_and_order` pins the structure on 5,000 folders with a duplicate folder; it passes on the old code as well (an equivalence check; no wall-time bound, per the test regime).

Dropped, with the reason:
- Tab element IDs keyed by `TabId`: I made the change and ran the tab tests: 33 of 39 failed, because about 400 test references address tabs by strip index (`("tab", 0usize)`, `rows("tab")`, in 80 files), and TabIds do not start at 0. Doing it needs the harness to map strip index to TabId at its element lookups first. The gain is only that gpui's per-element hover and press state follows a tab through a reorder or close. Reverted; propose a follow-up that adds the harness mapping first.
- Tab close buttons inside `Role::TabList`: the ticket says to check with a screen reader before changing the assertion, and I have none. Left as is; needs the owner or a person with one.

Checks (worker sandbox, `MANYHANDS_REQUIRE_SANDBOX=0`):
- `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `sh scripts/check-toolchain.sh`, `sh scripts/check-cli-no-gpui.sh`, desktop release lint (`cargo clippy --locked --features desktop --bin manyhands -- -D warnings`): all pass. (`cargo check --all-features` is covered by clippy.)
- `cargo test --locked --test e2e`: pass.
- `--lib repository::tests`, `--test local_authoring`, `--test mutation_relationships`: pass.
- `--bin manyhands desktop::` (whole desktop, 2119 tests): first run 2105 passed, 9 failed under heavy load (the run took 36 minutes). One was mine (the settings copy table lacked `email_line`): fixed. The other 8 (scheduler, submissions, polling_keyboard) passed when rerun together, 9 of 9 green. No SSH-harness target: `src/repository.rs` changed only inside `save_ticket`, which no remote case reaches.
- The two checks that ran no sandbox tests: none of these use `sandbox_or_skip`.
- Not done: I did not confirm by revert that the item_not_found, comment-problem and dependency-name tests fail without their fixes; each asserts an element the old code did not draw (or drew twice), which I judged enough.

Next: review.

— implementer, Hopper
