---
id: 01M967SMAK6TGK2GFHE5EBN1R8
title: 'Wave 07 Cycle 05 Design: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05 Design: The Guard And The Approval Check

Cycle document: [Wave 07 Cycle 05](../Cycles/wave-07-cycle-05-guard-and-approval-check.md). Plan: [implementation plan](2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md). Ticket: vh-j4qek (`01M91AM5Y32PZEESZFJ7P4NAG4`).

Status: **approved**, 2026-12-06 (Cycle document decision 8): revision 4 (`ae934ab0`), with the approval's edits in revision 5 (the status), and in revisions 6 and 7 the amendments made during execution (section Amendments In Execution; the owner's decisions 10 to 20 are in the Cycle document). Revisions 4 and 5 have not been independently reviewed; the design checkpoints of plan Tasks 3 and 7, the security review and the final review come later. Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the checkpoints, the security review and the final review. Revision 2 applied the three reviews of revision 1 and the owner's decisions 5 to 7; revision 3 the scoped re-review and the adversarial round of revision 2; revision 4 the third review (Cycle document, revision history).

## Intent And Approval Boundary

This design says how the Cycle document's Required Contract (K-1 to K-20) is built: the library types and functions, the order of the checks, the file-by-file merge, and the tests that prove them. The Cycle document's contract and the owner's decisions bind it; where the two differ, the Cycle document wins and the difference is a defect to fix. Rulings (R-n) are this design's engineering choices inside the contract, each with its cost if wrong.

## Conventions

- S, T, P, B and M are the RFC's: S the ticket branch's commit the worker was given, T the worker's tip of that branch, P the published primary's tip, B the merge base of T and P, M the merge base of S and B.
- A **version** of a path at a commit is its entry's object ID and raw mode (`filemode_raw`), or its absence. A **snapshot** is a commit's whole tree as a map from path (bytes) to version, files, symbolic links and submodule entries only, read through Part A's checks.
- **Raw front matter** is the YAML mapping `canonical::front_matter` returns for a file's text, before any field is read.
- File and line citations are at `origin/main` `b56e4bc6`, which holds Cycle 04 (merged at `f0ad4531`; its `src/factory/` equals the `de4668f9` revision 1 cited). Task 0 re-checks every one at the merged HEAD.

## Baseline Facts

F-1. Cycle 04's workflow (`src/factory/workflow.rs`): `pub struct Workflow { pub statuses, pub approval: String, pub reserved_statuses, pub reserved_fields, pub serves, pub queues, pub actions: BTreeMap<String, Action> }` (`:65-73`), with `is_reserved_status(&self, &str) -> bool` (the approval status or `reserved_statuses`), `is_reserved_field(&self, &str) -> bool` (`queue`, `assignee`, `worker`, `worker_since` from `ALWAYS_RESERVED_FIELDS` at `:25`, or `reserved_fields`), `action_for(&self, &str) -> Option<Action>` and `close_status(&self) -> Option<&str>` (`:77-96`). `pub fn parse_workflow(path: &str, text: &str) -> Result<Workflow, Vec<DefinitionProblem>>` (`:119`). A valid workflow attaches `close` to at most one status and never to a reserved one (`:360-398`).

F-2. Cycle 04's agent (`src/factory/agent.rs`): `pub struct AgentDefinition { pub name, pub harness, pub model, pub may_set: Vec<String>, pub take, pub prompt }` (`:20-28`); an empty `may_set` lets the agent set no status. `pub fn parse_agent(path, text) -> Result<AgentDefinition, Vec<DefinitionProblem>>` (`:61`) does not cross-check `may_set` against a workflow; `AgentEntry::is_valid` does.

F-3. `src/factory/mod.rs` declares private modules and re-exports their public items (`:7-43`); each `x_tests.rs` is attached as `#[cfg(test)] mod x_tests;` (`:56-75`) and reaches the module through `super::`. `read_tests.rs` has `REGULAR` (`:8`) and `commit(entries) -> (TempDir, Repository, Oid)` (`:49`), which makes one parentless commit signed `Test <test@example.com>`.

F-4. Item files (`src/canonical.rs`): a ticket is `.manyhands/tickets/<ID>/ticket.md` and a comment `.manyhands/comments/<item ID>/<comment ID>.md` (`classify_canonical_path`, `:844`, arms `:906-908`). `pub fn parse_item(path: &Path, source: &str) -> Result<CanonicalItem, ValidationProblem>` (`:518`) is pure, checks the path and the text, and returns the first problem. `pub(crate) fn front_matter(source: &str) -> Option<Mapping>` (`:600`) parses the front matter leniently. `pub fn validate_context(...)` (`:608`) adds the cross-item checks, a comment's parent and one ID per item among them. `ItemId` derives `Ord` (`:23-24`) and parses only uppercase Crockford ULIDs. `Ticket` (`:181-192`) keeps `slug`, `parent`, `deps` and the five field keys in `unknown`; `Comment` (`:476`) has `created_at: OffsetDateTime` (UTC) and `created_by: Option<String>`, any non-empty text without NUL.

F-5. Cycle 01's fields (`src/canonical/fields.rs`): `pub fn ticket_fields(&Ticket) -> TicketFields` (`:65`), whose `problems` are `FieldProblemCode`s (`:37`); a field problem leaves the ticket conforming and the field absent, and a null reads as absent. `pub fn is_valid_identity(&str) -> bool` (`:125`). The ticket keys Manyhands owns are `TICKET_KEYS` (`src/canonical/metadata.rs:83`).

F-6. The desktop's rule (`src/desktop/model/edit/fields.rs`): private `NOT_A_PERSON = "@manyhands.invalid"` (`:51`) and `fn is_person(identity) -> bool` (`:54-60`), true for a valid identity whose address, lowercased, does not end in `@manyhands.invalid`; used by the assignee suggestions (`:239`) and pinned by `queue_and_assignee_suggestions_follow_their_rules` (`fields_tests.rs:141`) and `identities_are_suggested_from_every_ticket` (`:217`), at `desktop::model::edit::fields::tests` (`fields.rs:302-304`).

F-7. The nearest existing proof over history is `src/repository/context_retirement/proof.rs`: `ProofRefusal { …, MissingObject, ShallowHistory, UnrelatedHistory, MultipleMergeBases, ContentMismatch }` (`:16-24`); `preservation` refuses on `is_shallow()`, reads both commits and trees, then requires exactly one entry from `merge_bases`, mapping `NotFound` to unrelated history (`:27-58`); `entries` (`:165`) walks a commit's trees with a stack and maps any failure to `MissingObject`.

F-8. Existing fixtures each do part of what the tables need: `closure/test_support.rs:62` `tree_commit` writes any mode through an `Index` built with `Index::new` and `IndexEntry`s; `item_merges_tests.rs` `Fixture::commit` takes several parents and a time; none sets an author different from the committer. `Index::add_frombuffer` fails on an index that `Index::new` made (`index.c:1500`), and writing a tree from an index refuses an entry whose blob does not exist.

F-9. libgit2 1.9.7, vendored by `libgit2-sys` 0.18.8 (a direct dependency, `Cargo.toml:25`), chooses a merge driver for a conflicting path by `git_attr_get(&value, repo, 0, path, "merge")` (`merge_driver.c:376`). That reads `$GIT_DIR/info/attributes`, the working tree's `.gitattributes`, the index, `core.attributesFile` and the system file. `merge=union` resolves a conflict silently; `-merge` or `binary` always conflicts. `git2` 0.20.4's `MergeOptions` has no option that stops the lookup.

F-10. `libgit2_sys::git_merge_file(out, ancestor, ours, theirs, opts)` (`lib.rs:3857`), with `git_merge_file_input` (`:1565`), `git_merge_file_input_init` (`:3697`) and `git_merge_file_result_free` (`:3865`), merges three buffers with libgit2's text merge and reads no attribute or driver; binary input is not automergeable. `git2`'s `Repository::merge_file_from_index` reaches the same merge through index entries.

F-11. libgit2 reads a commit-graph file whenever `objects/info/commit-graph` exists, with no configuration gate (`odb.c:751-752`), and a revwalk or merge base takes a commit's parents from it without reading the commit (`commit_list.c`, `git_commit_list_parse`). Grafts and shallow apply whenever a commit is parsed, in revwalks too (`commit_quick_parse`, `commit_list.c:115-140`; `commit.c:560-563`). Replace refs are never honoured. `objects/info/alternates` is always read; `GIT_ALTERNATE_OBJECT_DIRECTORIES` only for a repository opened from the environment. `Repository::is_shallow` (`repo.rs:437`) looks only at the Git directory's `shallow` and answers false on an error.

F-12. `git_merge_base` returns the newest of several merge bases by commit time (`merge.c:265-279`, `:555`); `Repository::merge_bases` (`repo.rs:2538`) returns all of them. No base is `ErrorCode::NotFound`, and so is a commit the walk cannot read (`merge.c:118`, `:250`). `merge_commits` merges unrelated histories against an empty tree without an error (`merge_annotated_commits` in `merge.c`).

F-13. libgit2's tree builder and index refuse an entry named `.git` in any case (`tree.c:57-62`, `GIT_PATH_REJECT_DOT_GIT`), and commit creation checks that the tree and parents exist (`commit.c:96-101`). `Odb::write` checks neither. Parsing a tree checks neither entry order nor duplicate names (`tree.c:394-443`), and `get_path` finds an entry by binary search (`tree.c:157-215`), so on a malformed tree it can miss an entry that iteration finds. `TreeEntry::filemode` normalises modes (`tree.c:35-55`: `160755` and `120755` read as `100755`, `170000` as `100644`); `filemode_raw` does not.

F-14. `icu_normalizer` 2.3.0 is in `Cargo.lock` (`:3947`) through `idna_adapter` 1.2.2, which takes it with `default-features = false` and its `compiled_data` feature, through `idna` and `url`, which `git2` uses. Its default features add `utf8_iter` and `utf16_iter`, and `utf16_iter` brings two crates the lock lacks, so the direct dependency takes `default-features = false` with `compiled_data`. `ComposingNormalizerBorrowed::new_nfc()` (`lib.rs:2430`) and `normalize(&self, &str) -> Cow<str>` (`:1499`).

F-15. A Manyhands ticket create branches from the primary checkout's HEAD (`src/repository.rs:2746-2753`) and commits only on the new branch. Manyhands' private refs are `refs/manyhands/closures/<operation>` during a close and `refs/manyhands/setups/<setup>/base` during setup; neither arises in a worker's local-only clone, where close refuses (Cycle 03).

F-16. Cycle 04's tests read two example blocks out of the RFC by their opening lines: the workflow block (`workflow_tests.rs:23`) and the first agent block (`agent_tests.rs:687`, `:696`).

F-17. libgit2 answers `Odb::exists` and object reads from its object cache before any backend (`odb.c:1031-1043`), so a removed loose object stays visible through a handle that has read it.

F-18. `MergeFileResult::content` (`git2` `merge.rs:383`) builds a slice from libgit2's pointer without a null check, and libgit2 leaves that pointer null for an empty merged result, so `content` on an empty clean merge is undefined behaviour.

F-19. A revwalk that hides refs uses a date heuristic (`limit_list`, `revwalk.c:471-505`, with `SLOP`), so under clock skew a hidden commit can be listed. A revwalk error names no commit.

F-20. `serde_yaml` 0.9.34 rejects duplicate keys (`mapping.rs:812-818`) and limits recursion depth to 128 (`de.rs:112`) and alias expansion. `Value::as_str` reads through a YAML tag.

F-21. The close merges through `merge_commits` with default options (`closure/checkpoint.rs:458` to `integration/prepare.rs:92`), so its merge reads gitattributes and detects renames.

F-22. The PRD is at 0.3 on main, with a changelog entry for Cycle 04's three amendment notes.

F-23. The canonical writer rewrites relationships on every save: `canonicalize_relationships` (`src/canonical.rs:1068`, private) sorts `deps` and drops a null `parent` and an empty `deps`; a `deps` with a repeated entry is kept as read.

F-24. `Reference::is_valid_name` (`git2` `reference.rs:68-71`) builds a `CString` with `unwrap`, so a name holding NUL panics.

F-25. libgit2 allocates through an allocator `git_libgit2_init` sets, and refuses every allocation before it; `libgit2_sys::init()` (`lib.rs:4711`) runs it once. `git_merge_file` leaves its result's pointer null when ours equals the base and theirs is empty (`xmerge.c:711-716`).

F-26. Git's NTFS checks know the short names `git~1`, `gitmod~1` to `gitmod~4` with the hashed `gi7eba`, and `gitatt~1` to `gitatt~4` with the hashed `gi7d29` (`path.c:340-341`); it knows nothing of `.manyhands`.

## Part A: Shared Pieces

`src/factory/identity.rs`:

- `pub const FACTORY_DOMAIN: &str = "manyhands.invalid"`, `pub const FACTORY_EMAIL: &str = "noreply@manyhands.invalid"`, `pub const DISPATCHER_NAME: &str = "Manyhands Factory"`.
- `pub struct FactoryIdentity { pub name: String, pub email: String }` with `pub fn worker(name: &str) -> FactoryIdentity` (`name`, `FACTORY_EMAIL`), `pub fn dispatcher() -> FactoryIdentity` and `pub fn text(&self) -> String` (`Name <email>`).
- `pub fn is_factory_address(email: &str) -> bool`: the text after the last `@`, compared ASCII case-insensitively, equals `FACTORY_DOMAIN` (K-16).
- The desktop's `is_person` keeps its signature and its behaviour and calls `is_factory_address` on the address; `NOT_A_PERSON` goes (R-11).

`src/factory/history.rs` (crate-private):

- `pub(crate) enum HistoryProblem { Grafts, Shallow, ReplaceRefs, Alternates, CommitGraph, MissingObject(Oid), WrongObjectType(Oid), MalformedTree(Oid), GitDirectory(Oid), TooLarge(Option<Oid>), TicketUnreadable, NoMergeBase(Oid, Oid), SeveralMergeBases(Oid, Oid), Unreadable(String) }`, each variant landing with its first use.
- `check_repository(&Repository) -> Result<(), HistoryProblem>` (K-1): a non-empty `shallow` and `info/grafts` under `path()` and `commondir()`, read directly rather than through `is_shallow` (F-11); any reference matching `refs/replace/*`; `objects/info/alternates`, `objects/info/commit-graph` and `objects/info/commit-graphs` under `commondir()`.
- `pub(crate) struct Bounds`, one field per row of K-3's table, with `Bounds::DEFAULT` holding K-3's values; `guard` and `approval_check` run with `DEFAULT`, and crate-private `guard_with` and `approval_check_with` take a `Bounds`, so that tests can show each bound at a small limit (R-35).
- `Reader` (one per check) holds the repository, a `Bounds` and the counters (K-3). Every object is read through it: `Odb::read_header` first, for its type (`MissingObject`, `WrongObjectType`) and size (`TooLarge`), then its content. `commit(Oid)` reads a commit (at most 1 MiB). `tree(Oid)` reads a tree (at most 16 MiB) and, once per ID per check, validates it whole (K-2): each name not empty, not `.` or `..`, without `/` or `\`; a set of the raw names, so that no name repeats, a file and a folder included; names strictly increasing in Git's order (a tree's name compared as if it ended in `/`); `filemode_raw` in the five allowed modes; each entry's object of the right type by `read_header`; no name whose special fold is `.git` (`GitDirectory`). `blob(Oid, limit)` reads a blob within its bound, counting toward the parsed-bytes budget when the agent added or changed it. `snapshot(commit)` and the new commits' tree walk are iterative, with a stack; the counters are per check: distinct trees validated, tree entries validated and tree bytes read, snapshot paths and their bytes across all of the check's snapshots, and each walk's depth and path length.
- `lookup(reader, commit, path) -> Result<Option<Version>, HistoryProblem>`: walks the path a level at a time, checking each tree on the path for names, order and repeats and the entry it takes for its type; it applies the object-size bounds and counts toward no other bound; an absent entry is `None`, any read failure an error (R-15).
- `merge_base(reader, a, b) -> Result<Oid, HistoryProblem>`: reads both commits first, then requires exactly one entry from `merge_bases`, `NotFound` being `NoMergeBase` (R-2, F-12). A commit deeper in the history that cannot be read also gives `NoMergeBase`; both refuse.
- `ticket_front_matter(reader, commit, &ItemId) -> Result<Option<Mapping>, HistoryProblem>`: `Ok(None)` when the ticket's `ticket.md` is absent; `Err(TooLarge)` over 256 KiB; `Err(TicketUnreadable)` when it is not a regular blob, not UTF-8 or its front matter does not parse. `status_of(&Mapping) -> Option<String>` is `Value::as_str` on `status` (R-21). The approval check memoises a status by the file's blob ID and reads `TooLarge` and `TicketUnreadable` as no status. Callers map `TicketUnreadable` to their rule's `ticket_unreadable`.
- `is_ancestor(reader, ancestor, commit) -> Result<bool, HistoryProblem>`: equal, or `graph_descendant_of`, called only on commits already read (F-11).
- `reachable(reader, tips, stop, limit) -> Result<(Vec<Oid>, Vec<Oid>), HistoryProblem>`: the commits reachable from the tips, stopping at any commit in `stop`, and the stop commits it reached, by an iterative walk that reads each commit, so a missing commit names itself; it gives up with `TooLarge` past `limit` commits, if one is given, before reading more (R-13, F-19). The published set and the approval walk take no limit.

`src/factory/paths.rs` (crate-private), K-9:

- `fold(&str) -> String`: NFC; each character's uppercase, then each resulting character's lowercase (`char::to_uppercase`, `char::to_lowercase`); NFC again; trailing `.` and ` ` trimmed (R-6).
- `special_fold(&[u8]) -> String`: the name read lossily as UTF-8, without Git's HFS+ ignorable code points, cut at its first `:`, folded, and NTFS short names taken as their long names by a port of Git's `is_ntfs_dot_generic` (`path.c:174-192`) for `gitmodules`/`gi7eba` and `gitattributes`/`gi7d29`, with `git~1` as `.git` and `manyha~1` to `manyha~4` as `.manyhands` (R-19).
- `check_tree_names(tree, is_root) -> Result<(), PathProblem>` with `pub(crate) enum PathProblem { NotUtf8(Vec<u8>), ManyhandsAlias(String), ShortName(String), FoldsAlike(String, String) }`, in that order: a name that is not UTF-8; a root entry whose special fold is `.manyhands` and that is not `.manyhands` (`ManyhandsAlias`), or whose name has the form of a short name, one to six characters, `~` and a digit (`ShortName`); then two entries whose folds are equal (`FoldsAlike`, the two in byte order). Two paths that fold alike always meet as two entries of one tree, so checking every tree of a commit once covers every path.
- `is_special(name: &str, special: &str) -> bool`: the name's special fold equals `special` (`.gitattributes`, `.gitmodules`).

## Part B: The Guard

`src/factory/guard.rs`, public:

```rust
pub struct RunWindow { pub began: OffsetDateTime, pub ended: OffsetDateTime }
pub struct GuardInput<'a> {
    pub ticket: &'a ItemId,
    pub remote: &'a str,
    pub primary: &'a str,
    pub given: &'a BTreeMap<String, Oid>,
    pub returned: &'a [(String, Oid)],
    pub worker: &'a FactoryIdentity,
    pub run: RunWindow,
    pub workflow: &'a Workflow,
    pub agent: &'a AgentDefinition,
    pub known_ids: &'a BTreeSet<ItemId>,
}
pub struct GuardPass { pub refs: BTreeMap<String, Oid>, pub new_commits: Vec<Oid>, pub new_tickets: Vec<ItemId>, pub began: String, pub status: String }
pub struct GuardRefusal { pub rule: GuardRule, pub subject: GuardSubject, pub reason: GuardReason }
pub enum GuardRule { Repository, NewCommits, Refs, Origin, Manyhands, Elsewhere, Paths, NewTickets }
pub enum GuardSubject { Repository, Ref(String), Commit(Oid), Object(Oid), Path(String) }
pub fn guard(repository: &Repository, input: &GuardInput<'_>) -> Result<GuardPass, GuardRefusal>;
```

`GuardRule::number(self) -> Option<u8>` gives the RFC's rule number (none for `Repository`); `GuardReason::as_str(self) -> &'static str` gives the snake_case name; `GuardRefusal` implements `Display` as `rule <n>: <subject>: <reason>`, a path or ref shown lossily as UTF-8 with control characters escaped. `GuardPass.refs` holds the ticket's branch when T is a new commit and each new ticket's branch; `began` is S's status; `new_commits` are in ID order. `GuardReason`, by rule:

| Rule | Reasons |
| --- | --- |
| Repository | `grafts`, `shallow`, `replace_refs`, `alternates`, `commit_graph`, `missing_object`, `wrong_object_type`, `malformed_tree`, `git_directory`, `too_large`, `unreadable` |
| 2, Refs | `invalid_ref`, `repeated_ref`, `not_a_commit`, `given_branch_missing`, `ticket_branch_missing`, `primary_missing`, `given_not_published`, `not_from_given`, `ref_changed`, `too_many_tickets` |
| 1, NewCommits | `author_not_worker`, `committer_not_worker`, `too_many_parents`, `parent_not_allowed`, `time_outside_run`, `too_many_commits`; for K-14: `ticket_unreadable`, `status_not_allowed`, `reserved_field_changed`, `other_ticket_changed`, `person_only_file` |
| 3, Origin | `no_merge_base`, `several_merge_bases` |
| 6, Paths | `not_utf8`, `manyhands_alias`, `short_name`, `folds_alike` |
| 4, Manyhands | `ticket_unreadable`, `ticket_not_regular`, `ticket_not_conforming`, `field_problem`, `reserved_field_changed`, `status_not_allowed`, `outside_the_ticket`, `comment_changed`, `comment_not_regular`, `comment_not_conforming`, `comment_author`, `comment_time`, `known_id`, `id_time`, `too_many_comments` |
| 5, Elsewhere | `person_only_file`, `known_id` |
| 7, NewTickets | `known_id`, `id_time`, `not_from_primary`, `no_merge_base`, `several_merge_bases`, `ticket_missing`, `outside_the_new_ticket`, `ticket_not_regular`, `ticket_not_conforming`, `field_problem`, `reserved_field_set`, `closure_set`, `status_reserved`, the `comment_*` reasons, and rule 6's reasons |

A `HistoryProblem` met at any step is reported under `Repository` with its reason and the object as subject (`too_large` with the object when there is one, else the repository), except that a merge base problem in rule 3 or rule 7 is reported under that rule, and `TicketUnreadable` under the rule reading the file. An ID's time is its ULID's milliseconds, within the run when between `run.began` floored to the second and `run.ended` rounded up to the next second. The order (K-15), each step returning its first refusal:

1. `check_repository`. Read every ref under `refs/remotes/<remote>/` once: P (`primary_missing`, under rule 2), the ticket's published branch, and the published set (`reachable` over all of them, a trusted history, without a limit).
2. **Rule 2, names and S.** Refs outside `refs/heads/` are dropped. Each other name: no NUL, then `Reference::is_valid_name` (`invalid_ref`); not listed before (`repeated_ref`); naming a commit by `read_header` (`not_a_commit`). S from `given` (`given_branch_missing`), T from `returned` (`ticket_branch_missing`). S reachable from the ticket's published branch (`given_not_published`). Each other returned ref: `refs/heads/manyhands/ticket/<X>` absent from `given` with `X` parsing as `ItemId` is a new ticket (more than 100: `too_many_tickets`); any other must equal its `given` value (`ref_changed`, subject the ref).
3. **The new commits.** `reachable` from the returned commits, stopping at published commits, with the limit 10,000 (`too_many_commits`, under rule 1). Missing objects name themselves here.
4. **Rule 2, T.** T is S; or T is new and S is among the published commits T's own walk stopped at, or an ancestor of one of them (`is_ancestor` over published commits only); or T is reachable from the ticket's published branch and descends from S. Otherwise `not_from_given`.
5. **Rule 1.** For each new commit, in ID order: author and committer name and email equal the worker's; at most two parents; each parent new, or reachable from the ticket's published branch, or from P; committer time (`time()`) between `run.began` floored to the second and `run.ended`, inclusive (R-5). Then every tree each new commit reaches through the `Reader` (K-2, K-3), each tree once.
6. **Rule 3.** B and M by `merge_base`; snapshots of S, T, B and M; for each path in their union, E per K-6, a file against a folder being a conflict; the agent's changes are the paths where T's version is not E, or E is a conflict.
7. **Rule 6.** `check_tree_names` on every tree of T, each once.
8. **Rule 4.** S's `ticket.md` through `ticket_front_matter` and `parse_item` (`ticket_unreadable`, subject its path). T's: present and mode `0o100644` (`ticket_not_regular`); readable (`ticket_unreadable`); `parse_item` as a ticket (`ticket_not_conforming`); no `ticket_fields` problem (`field_problem`); the protected keys (R-7) as S has them (`reserved_field_changed`); the status S's or allowed (R-8, `status_not_allowed`). Then each agent's change under `.manyhands/`, in path order: the ticket's `ticket.md` (already checked); paths `.manyhands/comments/<ID>/<name>.md` absent from S whose name parses as an `ItemId` (more than 1,000: `too_many_comments`): each mode `0o100644` (`comment_not_regular`), at most 256 KiB, then one `validate_context` of T's `ticket.md` and every comment of the folder at T, a problem naming a new comment being `comment_not_conforming` for it; then for each, `created_by` equal to the worker's `text()` (`comment_author`), `created_at` within the run (`comment_time`), its ID unknown (K-13, `known_id`) with its time within the run (`id_time`); a path of the folder present in S (`comment_changed`); anything else (`outside_the_ticket`).
9. **Rule 5.** Each agent's change outside `.manyhands/`: a part for which `is_special` is true for `.gitattributes` or `.gitmodules` (`person_only_file`); a path under `docs/` ending in `.md`, at most 1 MiB, whose front matter has `manyhands_managed: true` and an `id` that another changed managed document of T has, or that is known and is not the `id` E has at the same path or at a path T no longer has (`known_id`, R-23, R-34).
10. **Rule 7.** Each new ticket, in ID order: its ID known (K-13) or the name of a local or published `manyhands/ticket/` or `manyhands/document/` branch (`known_id`); its time within the run (`id_time`); a new commit reachable from its tip with a parent that is neither new nor reachable from P (`not_from_primary`); its merge base with P (`no_merge_base`, `several_merge_bases`); `check_tree_names` on its tip's trees; its own `ticket.md` absent at the base and present at the tip (`ticket_missing`); each path where the tip's version differs from the base's must be that `ticket.md` or an added file in its own comment folder (`outside_the_new_ticket`); the `ticket.md` regular (`ticket_not_regular`), readable, conforming (`ticket_not_conforming`), with no field problem (`field_problem`), no non-null key for which `is_reserved_field` is true (`reserved_field_set`), no `closed_at` or `closed_by` (`closure_set`), and an unreserved status (`status_reserved`); its comments as in rule 4.
11. **K-14** (reported under rule 1, subject the commit). For each new commit, in ID order: the assigned ticket's `ticket.md` by `lookup`, when present, readable (`ticket_unreadable`), with an allowed status (`status_not_allowed`) and the protected keys as S has them (`reserved_field_changed`); each new ticket's by `lookup`, when present, readable, with no non-null reserved field and no closure key (`reserved_field_changed`) and no reserved status (`status_not_allowed`); then, unless the commit's `.manyhands/tickets/` tree ID is one of its parents', every other ticket folder's `ticket.md` version one of the parents' at that path, absent included (`other_ticket_changed`). Every path in the commit whose last part `is_special` for `.gitattributes` or `.gitmodules` has a version one of its parents has (`person_only_file`); the walk compares the commit's trees with its parents' and descends only into trees whose IDs differ.
12. Pass: the refs to publish (the ticket's branch only when T is new), the new commits, the new tickets' IDs, S's status and T's status.

## Part C: The Approval Check

`src/factory/approval.rs`, public:

```rust
pub trait FactoryRecords {
    fn seen_from_remote(&self, commit: Oid) -> bool;
    fn published_by_factory(&self, commit: Oid) -> bool;
    fn run_began_at(&self, commit: Oid) -> Option<String>;
}
pub struct ApprovalInput<'a> {
    pub ticket: &'a ItemId,
    pub remote: &'a str,
    pub tip: Oid,
    pub primary: Oid,
    pub workflow: &'a Workflow,
    pub records: &'a dyn FactoryRecords,
}
pub struct ApprovalHolds { pub approval: Oid, pub approver: String }
pub struct ApprovalVoid { pub step: Option<u8>, pub reason: ApprovalReason, pub commit: Option<Oid>, pub path: Option<String> }
pub fn approval_check(repository: &Repository, input: &ApprovalInput<'_>) -> Result<ApprovalHolds, ApprovalVoid>;
```

`ApprovalReason` (with `as_str`, and `Display` on `ApprovalVoid`): the repository reasons of Part B and `behind_published` (step none); `no_approval`, `concurrent_approvals` (step 1); `revoked` (step 2); `no_close_action`, `not_close_status` (step 5); `close_not_from_approved_run`, `close_before_approval` (step 3); `no_merge_base`, `several_merge_bases`, `merge_conflict`, `content_changed`, `close_conflict` (step 4).

The order (K-20):

1. `check_repository`. Every commit reachable from T (`reachable` without a limit, R-9). The ticket's published branch (`refs/remotes/<remote>/manyhands/ticket/<ID>`) must exist and be among them (`behind_published`).
2. For each commit: its status (Part A, memoised by blob ID; an unreadable or oversize file is no status), whether it sets its status, and whether it is a person's change (`!records.published_by_factory(c)` and `!is_factory_address(author email)`). Whether a commit changes its status (K-18) is decided in step 4, once A is known.
3. **Step 1.** Candidates: person's changes with `records.seen_from_remote(c)` that set the approval status. None: `no_approval`. For each pair, `is_ancestor` one way or the other, or `concurrent_approvals` with the later in ID order. A is the candidate every other one is an ancestor of; `approver` is its author as `Name <email>`.
4. **Step 2.** The first commit, in ID order, that is a person's change, is not A and is not an ancestor of A, and changes its status to a value other than the approval status, a commit with a parent that is A or descends from A being compared with those parents only (K-18): `revoked`.
5. **Step 5.** `workflow.close_status()` is `None`: `no_close_action`. T's status differs from it: `not_close_status`.
6. **Step 3.** From T, follow every parent whose status is the close status; the commits reached that have no such parent are the setters (R-14). Each setter must have `records.run_began_at(c)` equal to the approval status (`close_not_from_approved_run`) and A as an ancestor (`close_before_approval`). Every commit on those paths, T included, that the factory published and that is not authored as `Manyhands Factory <noreply@manyhands.invalid>` must have `run_began_at` equal to the approval status (`close_not_from_approved_run`, R-31).
7. **Step 4.** Part D.
8. Holds: A and its author.

## Part D: The File-By-File Merge And Step 4

`src/factory/merge.rs` (crate-private): `merge_snapshots(reader, base: &Snapshot, ours: &Snapshot, theirs: &Snapshot) -> Result<Snapshot, MergeProblem>` with `enum MergeProblem { Conflict(Vec<u8>), History(HistoryProblem) }`. For each path in the union, with `b`, `o` and `t` its three versions:

- `o == t`: `o`. `o == b`: `t`. `t == b`: `o`.
- All three present with modes `0o100644` or `0o100755`, and the modes resolvable (equal, or one side equal to the base's, which takes the other's): the content by blob IDs first (ours' ID equal to the base's gives theirs', and the reverse); when both blob IDs differ from the base's and each other, `file_merge` of the three blobs, each at most 16 MiB (else a conflict, R-24); when it is automergeable, its content hashed as a blob with `Oid::hash_object` (nothing is written), in the resolved mode; otherwise a conflict.
- Anything else (added on both sides with different content, changed on one side and removed on the other, symbolic links or submodules changed on both sides, a mode clash): a conflict.
- A path that is a file in the result while another path of the result lies under it as a folder: a conflict.

`file_merge(base: &[u8], ours: &[u8], theirs: &[u8]) -> Result<Option<Vec<u8>>, HistoryProblem>` is the Cycle's one `unsafe` block: `libgit2_sys::init()` first (F-25), then `git_merge_file` over three `git_merge_file_input`s initialised by `git_merge_file_input_init`, default options; `None` when not automergeable; the content copied out, empty when libgit2's pointer is null; the result always freed (R-16, F-18).

Step 4 (K-19): B by `merge_base(T, P)`; when A is B or `is_ancestor(B, A)`, X is A's snapshot; otherwise `merge_snapshots` over the snapshot of `merge_base(A, B)`, A's and B's (`merge_conflict` with the path). Then T's snapshot is compared with X's. A path `.manyhands/comments/<ID>/<name>.md`, whose name parses as an `ItemId` and whose blob, at most 256 KiB, parses as a comment of the ticket, is left out on whichever side has it so. The ticket's `ticket.md`: the same mode on both sides, and then equal versions match; otherwise, when both blobs can be read (a merged one cannot: it was only hashed) and parse through `front_matter` and `parse_item`, their raw mappings without `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since`, a null and an empty `deps` equal to an absent key and `deps` compared as a set (R-22, F-23), must be equal and their bodies equal; otherwise they differ. Every other path matches only on an equal version. The first path in byte order that differs is `content_changed`. Last, `merge_snapshots` over the snapshot of `merge_base(T, P)`, T's and P's must have no conflict (`close_conflict` with the path, decision 6).

## Part E: The Library Surface

`src/factory/mod.rs` adds `mod approval; mod guard; mod history; mod identity; mod merge; mod paths;` and re-exports `approval::{ApprovalHolds, ApprovalInput, ApprovalReason, ApprovalVoid, FactoryRecords, approval_check}`, `guard::{GuardInput, GuardPass, GuardReason, GuardRefusal, GuardRule, GuardSubject, RunWindow, guard}` and `identity::{DISPATCHER_NAME, FACTORY_DOMAIN, FACTORY_EMAIL, FactoryIdentity, is_factory_address}`. `Cargo.toml` gains `icu_normalizer = { version = "2.3", default-features = false, features = ["compiled_data"] }` (R-6, F-14).

## Testing

Library unit tests only, each table-driven, over local `git2` repositories in temporary directories with fixed times; no clock, no sleep, no network, no CLI. Nothing here touches a path in AGENTS.md's SSH table, so the gate is the static gates and the fast tier.

- **The fixture**, `src/factory/history_fixture.rs` (`#[cfg(test)]`), each helper landing with the first test that uses it (R-17):
  - `World::new()`: `Repository::init` in a `TempDir`; a fresh `World` per row, so that a planted file or a cached object never leaks into the next row.
  - `World::commit(&CommitSpec) -> Oid`: the commit text written with `Odb::write`, so that any author, committer, times and parents are possible (F-13); its tree either given, or the base commit's tree with edits applied through an `Index` (`Index::new`, `read_tree`, `Repository::blob`, `Index::add` with an `IndexEntry` and its mode, `remove_path`, `write_tree_to`).
  - `World::raw_tree(&[(&[u8], u32, Oid)], ordered: bool) -> Oid`: a tree written with `Odb::write`, in Git's order unless the row wants it out of order, for names and modes an `Index` refuses.
  - `World::set_ref`, `World::plant(path, bytes)` (a file under the Git directory), `World::remove_object(Oid)` (clears the read-only bit, deletes the loose file) and `World::reopen() -> Repository` (a new handle with an empty cache, F-17); a check after a removal runs on the reopened handle.
  - Text builders `ticket_text`, `comment_text` and `document_text`; `WORKFLOW`, the RFC's example workflow without `serves` and queues; `workflow_without_priority()` (no `reserved_fields`); `agent(may_set)` through `parse_agent`.
- **Tables:** `identity_tests`, `history_tests`, `paths_tests`, `merge_tests`, `guard_tests` (one table per rule, every commit's ticket files, the attack table, a clean pass) and `approval_tests` (steps 1, 2, 3 and 5; step 4; and `merge=union` planted in the clone's `info/attributes` and working tree).
- **Red first:** each table is run once against a stub that passes everything and once against one that refuses everything, and each row is red in one of the two; a row green in both is reworked.

## Named Edits To Pre-Existing Tests

None. The evidence for the claim: no test pins the crate's dependencies or `src/factory/`'s module list; the desktop's two tests of F-6 pin `is_person`'s behaviour, which does not change, and run unchanged in Task 1; Cycle 04's tests read the RFC's example blocks (F-16), which the amendments leave alone; nothing else reads the RFC or PRD text. A test that fails anyway is logged as E-1 onward in the ledger with its reason, under the owner's test-edit approval.

## Document Amendments

- D-1. **Implementation Queues RFC, "The guard"**: a dated amendment after the section, recording decisions 1, 5 and 7 (every ticket file in every new commit; rule 3 against the merge of S and the primary; the hardening refusals), K-1's commit-graph refusal, single merge bases, the comment folder's path, "regular" as mode `100644`, the special names, the guard's own reading of the published refs, committer time only, and the order of the checks. No example block changes (F-16).
- D-2. **Implementation Queues RFC, "The approval check"**: a dated amendment after the section, recording decision 2 (step 4's merge), decision 3 (steps 1 and 2, with unseen revocations), decision 6 (the close's merge), the published branch check, step 3's setters after A, the order 1, 2, 5, 3, 4, and that the check reads whether a commit was seen from the remote, not the order.
- D-3. **Implementation Queues PRD**: amendment notes under `MH-DISPATCH-003` (its third clause is judged on the run's net result, RFC decision 7; decision 1) and under `MH-WORKFLOW-002` (a clean merge of the primary keeps an approval when it merges file by file without renames and the close's merge does not conflict; decisions 2 and 6), in the form Cycle 04 used, with the version moved to 0.4 and a changelog entry like 0.3's (R-12, F-22).

## Rulings

- R-1. **Commit-graph files refuse** (K-1): libgit2 trusts them without reading the commits (F-11). Cost if wrong: a person's `git gc` in the dispatcher's clone stops the factory until the file is removed.
- R-2. **Exactly one merge base, both commits read first** (K-4), as `context_retirement::proof` does (F-7), since libgit2 picks one of several by commit time, which a worker chooses, and reports a missing commit as no base (F-12). Cost if wrong: a criss-cross between a ticket branch and the primary refuses every run and voids every approval on it until a person merges.
- R-3. **Objects are checked once per check**: each tree read and validated once, each blob's type and size taken from `read_header` without reading its content, except the ticket, comment and document files the rules parse and the files step 4 merges. Cost if wrong: a corrupt blob whose header reads passes.
- R-4. **"Regular" is mode `100644`** for `ticket.md` and comments. Cost if wrong: an agent that marks its ticket executable is refused.
- R-5. **The committer's time only, inclusive, to the second**, with the run's start floored, as the RFC's "a commit time within the run" says. Cost if wrong: none for safety; an author time an agent sets passes.
- R-6. **NFC through `icu_normalizer`**, already built, without its default features (F-14); each character upper- then lowercased, which folds `ſ`, `ı`, the Kelvin sign and final sigma as the file systems do and `ß` as `ss`. Cost if wrong: over-refusal of two names in one folder that differ only so; names equal only under other foldings are not caught.
- R-7. **The protected keys** of the ticket's `ticket.md`, compared raw against S per key, a null equal to an absent key (R-22): `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and every `reserved_fields` entry. `priority` is protected only when the workflow reserves it, as the RFC's example does. Cost if wrong: a workflow that wants `priority` fixed must reserve it.
- R-8. **An allowed status** is S's, or one in the agent's `may_set` for which `is_reserved_status` is false. `may_set` is used as given, and the caller passes the definition of a valid `AgentEntry` (F-2). Cost if wrong: none for safety, since a reserved status in an unchecked `may_set` is still refused.
- R-9. **The approval check reads every commit reachable from T**, so a revocation reached through another branch is still seen; its status lookups count toward none of the tree and path bounds (K-3). Cost if wrong: on a long history the check reads one path per commit, which grows with the history (Known Limits).
- R-10. **Known IDs** as K-13. Cost if wrong: an ID only another clone's index knows is not caught; the caller's index is the dispatcher's own.
- R-11. **The desktop calls the library's rule**, keeping its behaviour. Cost if wrong: one more file touched in this Cycle.
- R-12. **The PRD goes to 0.4**, with a changelog entry for this Cycle's two notes, as Cycle 04 took it to 0.3 (F-22). Cost if wrong: one more PRD edit.
- R-13. **Exact reachability** for the published set, the new commits and the approval walk, by reading each commit, not a revwalk that hides refs (F-19). Cost if wrong: every check walks the published history once; a repository of many thousand commits costs a second or so.
- R-14. **Step 3 follows every parent** that carries the close status, so every setter must qualify. Cost if wrong: a merge of two lines that each set the close status needs both to have come from an approved run.
- R-15. **A path is looked up a level at a time** over validated trees, an absent entry being `None` and any read failure an error. Cost if wrong: none; slower than `get_path` by a linear scan per level.
- R-16. **The file merge calls `libgit2_sys::git_merge_file`** with a null check, since `git2`'s `MergeFileResult::content` is unsound on an empty result (F-18), and decides content by blob IDs before calling it. Cost if wrong: one `unsafe` block to review.
- R-17. **The fixture**: a fresh repository per row, a reopened handle after a removal, an `Index` fed by `Repository::blob`, raw trees and commits by `Odb::write` (F-8, F-13, F-17). Cost if wrong: slower tests.
- R-18. **The bounds** of K-3, with their mechanism decided at Task 3's design checkpoint. Cost if wrong: a repository or run beyond a bound is refused until the bound moves, which is the owner's call.
- R-19. **The special fold's aliases**: Git's HFS+ ignorable code points, an NTFS stream suffix, Git's NTFS short-name loop for `.gitmodules` and `.gitattributes` (F-26) ported whole, `git~1`, and `manyha~1` to `manyha~4`; and any root entry shaped like a short name refuses, since `.manyhands`' hashed short name is not known. Cost if wrong: an alias on another file system is not caught for special names; a legitimate root entry like `BACKUP~1` is refused.
- R-20. **The guard reads the published refs once, at its start**, so its answer is about one state of them. Cost if wrong: a poll between the read and the answer is not seen; obligation 5 on Cycle 06 holds the lock.
- R-21. **A status is `Value::as_str`**, which reads through a YAML tag, as `parse_item` does. Cost if wrong: none for safety.
- R-22. **A null equals an absent key** wherever raw keys are compared, as `ticket_fields` reads them; in step 4 an empty `deps` does too, and `deps` is a set, as the canonical writer leaves them (F-23). Cost if wrong: a reordering of `deps` is not a change.
- R-23. **A managed document** is a changed `.md` file under `docs/` whose front matter has `manyhands_managed: true`; it is read whole up to 1 MiB, larger is `too_large`. Its ID may repeat E's at the same path or at a path T no longer has (a move), and must be unique among T's changed managed documents. Cost if wrong: a changed `.md` file under `docs/` over 1 MiB is refused.
- R-24. **Step 4 merges files of at most 16 MiB**; a larger file changed on both sides is a conflict. Cost if wrong: such a file voids the approval.
- R-25. **IDs order the walks' answers**: new commits, `concurrent_approvals` and `revoked` name the first commit in ID order, so an answer does not depend on commit times. Cost if wrong: none for safety.
- R-26. **Refs outside `refs/heads/` are ignored**, not refused: they are never published (obligation 6). Cost if wrong: an agent's tag or stash is lost.
- R-27. **New IDs' times within the run**, from their ULIDs, so that an agent cannot backdate a ticket to the front of the oldest-first order. Cost if wrong: none for safety.
- R-28. **A status change after A is judged against the parents after A** (K-18). Revision 1 compared with every parent, which let a person's merge that keeps another line's status against the approved line go uncounted; revision 2 compared with any parent, which revoked on a person's ordinary merge from a stale checkout. Comparing a commit after A with its parents after A counts the first and not the second; a commit not after A is compared with every parent. Cost if wrong: Task 7's required outcomes catch it at the checkpoint.
- R-29. **The pass names only the refs to publish** and S's status, so Cycle 06 publishes nothing else and records the start status the guard read. Cost if wrong: none.
- R-30. **T must be S, new, or on the ticket's published branch** (K-7), so a worker cannot move its branch onto another branch's published commit. Cost if wrong: none for an ordinary run.
- R-31. **Every factory commit on the close status's path comes from an approved run** (K-18), the dispatcher's own commits excepted by their author (the guard keeps a worker from authoring as the dispatcher, K-8), so a later run cannot carry an older close status forward past a revocation. Cost if wrong: a run that began elsewhere and touched a ticket already at the close status voids its approval.
- R-32. **Bounds are counted per check**, across all of a check's snapshots and walks, with totals for tree entries, tree bytes and snapshot paths (K-3), so a run of many large distinct trees is bounded in time as well as memory. Cost if wrong: a very large repository refuses until the totals move.
- R-33. **The pass names the ticket's branch only when T is new**, so publishing it never rewinds the published branch. Cost if wrong: none.
- R-34. **A managed document's ID is judged against E** (K-12), so an agent's move of a document the primary added since S passes. Cost if wrong: none.
- R-35. **Bounds are a value**, `Bounds::DEFAULT` holding K-3's table, so that each bound's logic is tested at a small limit and one test pins the defaults; building 20,000,000 entries or 1,000,000 trees in a unit test would cost minutes and gigabytes. Cost if wrong: the defaults are tested only by that pin, not by inputs at their full size.

## Known Limits

The Cycle document's Known Limits.

## Unverified

- That `find_tree` and iteration read a tree written by `Odb::write` with a `.git` entry and out of order (F-13); Task 3's malformed-tree rows show it.
- That `git_merge_file` with default options neither reads attributes nor writes objects (F-10); Task 8's `merge=union` row and an object count before and after show it.
- That `read_header` answers for a packed object without inflating it; the bounds rows of Task 3 show the refusal comes before a read.

## Design Checkpoint Obligations

Task 3 (trees, bounds and rule 1) is test-first and stops for a design checkpoint before its code: the bounds drew findings in every review round, so K-3 states them as required outcomes and the mechanism is decided there. The checkpoint shows its tests, one row per bound at its limit (passing) and one past it (refusing), and the hostile inputs of the adversarial rounds: a 21-level tree of `{a: T, b: T}`, a 129-level chain, a deep chain of long names ending in a wide reused tree, a commit object over 1 MiB, a tree object over 16 MiB, 10,000 new commits each with a distinct root tree of many entries, 1,001 new comments sharing one body, and a `ticket.md` of 257 KiB. It states, for each counter, what it counts and where it is checked, and how each walk stays iterative and stops before it reads past its bound. The orchestrator records the outcome in the ledger before the code is written; a change to a bound's value stops for the owner.

Task 7 (steps 1, 2, 5 and 3) is test-first and stops for a design checkpoint before its code: the definitions of a revocation and of the close status's path drew findings in all three rounds, so its rows are the required outcomes (the plan lists them) and the code must meet every row; a row the definitions of K-18 cannot meet stops for the owner rather than changing the definition silently.

The security-focused review (plan Task 9) is the last extra gate: its findings go through the fix loop before the final review.

## Alternatives Rejected

- **The net effect only**: decision 1.
- **libgit2's tree merge with attributes shut out**: decision 2.
- **The first-seen order for "later"**: decision 3.
- **The RFC's literal rule 3**: decision 5.
- **Leaving the close's merge to the close**: decision 6.
- **`MergeFileResult::content`**: unsound on an empty result (R-16).
- **A revwalk that hides the published refs**: its date heuristic (R-13).
- **Full path lists for rule 6**: names are checked per tree, which bounds the work by the trees, not the paths (Part A).
- **A status change that differs from any parent's** (revision 2): it revoked approvals on ordinary merges (R-28).
- **Refusing refs outside `refs/heads/`** (revision 2): an agent's stash or tag would refuse its run (R-26).
- **A refusal per rule collected into a list**: the first is enough to flag the ticket, and a fixed order makes the answer stable.
- **`unicode-normalization`**: a new crate, where `icu_normalizer` is already built.

## Risks

- **The guard is the boundary.** A fault publishes or merges unapproved work. Every rule and every attack is a table row shown red first, and plan Task 9's reviewer is briefed to construct a run that passes but should not, and an approval that holds but should not.
- **Libgit2 behaviour read from source, not run** (Unverified). Each is pinned by a test before the code relies on it.
- **The obligations on Cycle 06.** The checks are only as good as their inputs; the Cycle document lists eight obligations, which Cycle 06's planning must carry.

## Amendments In Execution

Made during plan Tasks 0 to 8 (2026-12-06 and 2026-12-07); each is recorded, with its evidence, in the execution ledger (`docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md` on the ticket branch), and the owner's decisions 10 to 16 in the Cycle document's revision 7. Where this section and the text above differ, this section holds.

- Part A, `merge_base` (correction C-3, ruling X-1): only "no merge base" is `NotFound`; any other error of `merge_bases`, among them a commit the walk cannot read deep in history, is `Unreadable`. The sentence "A commit deeper in the history that cannot be read also gives `NoMergeBase`" and R-2's "reports a missing commit as no base" no longer hold.
- Part A, `reachable` (Task 2): a commit is marked seen when it is queued, a stop is recorded once and never queued, and the limit counts commits read plus queued, so the pending stack never exceeds the limit.
- Part A, `Reader::tree` and the bounds (Task 3's design checkpoint, amendments A-1 to A-5, rulings X-4 and X-5): a walked tree stores its height and longest path, so a subtree shared at several depths is judged on every route; distinct trees are counted by one set per reader; a tree is malformed unless its size equals that of its entries written canonically (so `+100644` and zero-padded modes refuse); the snapshot keeps per-tree leaf counts and, for a tree with an empty child folder, its non-empty entries, refusing before it enumerates and never entering an empty folder.
- Part A, `lookup` and `ticket_front_matter` (A-6, P-3): `lookup` checks each tree's names, order and repeats once, and the mode and type of the entry it takes, counting toward no bound; "a regular blob" is mode `100644` or `100755`, and rule 4 checks S's `ticket.md` for `100644` itself.
- Part A, E (ruling X-6): a path that is a file on one side of the merge and a folder on the other is a conflict, with every path below it, whatever the base holds, as K-6 says; `merge_snapshots` reuses this decision.
- Part B, step 6 (P-5): `agent_changes` takes the four snapshots, each taken once and kept for steps 8 and 9.
- Part B, step 10 (Task 6): rule 7 walks a new ticket's tree only along its own folders (`.manyhands`, `.manyhands/tickets`, `.manyhands/tickets/<ID>`, `.manyhands/comments`, `.manyhands/comments/<ID>`); any other differing entry, a folder included, refuses `outside_the_new_ticket`.
- Part B, step 11 (correction C-7, rulings X-7 to X-9, decision 10): the new commits are checked parents-first (ties by commit ID), not in ID order; special files are compared through interned per-tree projections of their special content, a single-parent commit at once, a merge by the names it or all its parents hold; each compared name counts toward K-3's tree entries in all (decision 10). Other tickets' files are compared through per-tree summaries; `lookup` memoises its steps.
- Part C, step 1 (decision 11, ruling X-10): A is the candidate every other candidate is an ancestor of; when none is, the answer is `concurrent_approvals`, naming the first candidate in ID order that is concurrent with an earlier one.
- Part C, step 3 (decision 12, B-3, B-4): a setter must be published by the factory from a run that began at the approval status; every other commit on the close status's path that the factory published or whose author's address is the factory's must come from such a run, the dispatcher's own (its exact identity) excepted.
- Part C, ancestry and refs (rulings X-11, X-12): "descends from A" and "ancestor of A" come from two ancestry sets built once per check; a symbolic published ticket ref refuses as `unreadable`; a published ticket ref naming a blob or tree answers `behind_published`.
- Part D (R-24, decisions 15 and 16): a file over 16 MiB or 1,000,000 lines on any side is a conflict, counted before libgit2's merge; step 4 compares front-matter keys and nulls exactly (a tagged key is a different key; a tagged null is not null), with a null equal to an absent key only for `parent` and the excluded keys, and a null, empty or absent `deps` alike.
- Part C, steps 1 and 2 (decision 20): a commit with no parents changes the ticket's status only when its `ticket.md` has a status, so a squashed subtree or an unrelated history merged after the approval does not revoke it.
- Part B, after the security review of plan Task 9 (decisions 17 to 19, rulings X-13 to X-15): rule 5 judges `docs/` with its first part folded (`Docs/`, `DOCS/`, HFS+ ignorables removed) and refuses changes to the forges' CI configuration as `person_only_file` (the Cycle document's K-12 list), and K-14 checks those paths in every new commit, compared per root name with memoised children, every comparison charged; rule 1 reads a new commit's raw header and refuses a second `author` or `committer` line (with those reasons) or a NUL (`unreadable`); only `refs/heads/manyhands/` and `refs/remotes/<remote>/manyhands/` ticket and document refs name an ID; the IDs of the managed documents T changes are known to the run's other new items; K-14's distinct ticket-file versions count toward the parsed-bytes bound; the root short-name shape takes several digits, as libgit2's does. Manyhands' comment-thread readers walk reply chains without recursion (decision 18).

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | `git2` cannot stop merge drivers | decision | Cycle decision 2; Part D | F-9, F-10 |
| Planning research | Commit-graph trusted without reading commits | ruling | R-1 | F-11 |
| Planning research | Several merge bases | ruling | R-2 | F-7, F-12 |
| Planning research | The tree builder refuses `.git` names | ruling | The fixture writes raw trees (R-17) | F-13 |
| Planning research | An "ours" merge passes the RFC's rule 3 | decision | Cycle decision 5 | RFC rule 3, "Testing" |
| Planning research | The RFC's example blocks are read by tests | ruling | D-1 leaves them | F-16 |
| Reviews of revision 1 | See the Cycle document's Review Record | decision, settled and ruling | Decisions 5 to 7; R-13 to R-25; F-11 and F-14 corrected, F-17 to F-22 added; Parts A to D rewritten | Each finding checked against the source or its authority |
| Reviews of revision 2 | See the Cycle document's Review Record | settled and ruling | K-2, K-3 (required outcomes, Task 3's design checkpoint), K-7, K-9, K-11, K-12, K-14, K-15, K-18, K-19; Parts A and B rewritten; F-23 to F-26; R-26 to R-30 | Each finding checked against the source |
| Review of revision 3 | See the Cycle document's Review Record | ruling | K-3, K-7, K-9, K-12, K-14, K-15, K-17, K-18; Parts A to C revised; R-6, R-19, R-28 revised; R-31 to R-34; Task 7's design checkpoint | Each finding checked against the source |
