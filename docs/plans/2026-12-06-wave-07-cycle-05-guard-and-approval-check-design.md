---
id: 01M967SMAK6TGK2GFHE5EBN1R8
title: 'Wave 07 Cycle 05 Design: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05 Design: The Guard And The Approval Check

Cycle document: [Wave 07 Cycle 05](../Cycles/wave-07-cycle-05-guard-and-approval-check.md). Plan: [implementation plan](2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md). Ticket: vh-j4qek (`01M91AM5Y32PZEESZFJ7P4NAG4`).

Status: **draft**, revision 2, not independently reviewed since revision 1. Revision 2 applies the three reviews of revision 1 and the owner's decisions 5 to 7 (Cycle document, revision history).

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

## Part A: Shared Pieces

`src/factory/identity.rs`:

- `pub const FACTORY_DOMAIN: &str = "manyhands.invalid"`, `pub const FACTORY_EMAIL: &str = "noreply@manyhands.invalid"`, `pub const DISPATCHER_NAME: &str = "Manyhands Factory"`.
- `pub struct FactoryIdentity { pub name: String, pub email: String }` with `pub fn worker(name: &str) -> FactoryIdentity` (`name`, `FACTORY_EMAIL`), `pub fn dispatcher() -> FactoryIdentity` and `pub fn text(&self) -> String` (`Name <email>`).
- `pub fn is_factory_address(email: &str) -> bool`: the text after the last `@`, compared ASCII case-insensitively, equals `FACTORY_DOMAIN` (K-16).
- The desktop's `is_person` keeps its signature and its behaviour and calls `is_factory_address` on the address; `NOT_A_PERSON` goes (R-11).

`src/factory/history.rs` (crate-private):

- `pub(crate) enum HistoryProblem { Grafts, Shallow, ReplaceRefs, Alternates, CommitGraph, MissingObject(Oid), WrongObjectType(Oid), MalformedTree(Oid), TooLarge(Option<Oid>), TicketUnreadable, NoMergeBase(Oid, Oid), SeveralMergeBases(Oid, Oid), Unreadable(String) }`, each variant landing with its first use.
- `check_repository(&Repository) -> Result<(), HistoryProblem>` (K-1): a non-empty `shallow` and `info/grafts` under `path()` and `commondir()`, read directly rather than through `is_shallow` (F-11); any reference matching `refs/replace/*`; `objects/info/alternates`, `objects/info/commit-graph` and `objects/info/commit-graphs` under `commondir()`.
- `Reader` (one per check): holds the repository, the set of tree IDs already validated, and the count of tree entries walked (K-3). `commit(Oid)` reads a commit, checking its type. `tree(Oid)` reads and, once per ID, validates a tree (K-2): each entry's name not empty, not `.` or `..`, without `/`; names strictly increasing in Git's order (a tree's name compared as if it ended in `/`); `filemode_raw` in the five allowed modes; for a `040000` entry the object a tree, for a file or link entry `Odb::read_header` a blob (R-3). `snapshot(commit) -> Result<Snapshot, HistoryProblem>` walks iteratively with a stack, counting entries, depth and path length (K-3). `blob(Oid, limit) -> Result<Vec<u8>, HistoryProblem>` checks the size with `read_header` before reading (`TooLarge`).
- `lookup(reader, commit, path) -> Result<Option<Version>, HistoryProblem>`: walks the path a level at a time with `tree()` and a linear search of the validated entries; an absent entry is `None`, any read failure an error (R-15).
- `merge_base(reader, a, b) -> Result<Oid, HistoryProblem>`: reads both commits first, then requires exactly one entry from `merge_bases`, `NotFound` being `NoMergeBase` (R-2, F-12).
- `ticket_front_matter(reader, commit, &ItemId) -> Result<Option<Mapping>, HistoryProblem>`: `Ok(None)` when the ticket's `ticket.md` is absent; `Err(TicketUnreadable)` when it is not a blob, over 256 KiB, not UTF-8 or its front matter does not parse; and `status_of(&Mapping) -> Option<String>` (`Value::as_str` on `status`, R-21). Callers map `TicketUnreadable` to their rule's `ticket_unreadable`.
- `is_ancestor(reader, ancestor, commit) -> Result<bool, HistoryProblem>`: equal, or `graph_descendant_of`, called only after `check_repository` (F-11).
- `reachable(reader, tips) -> Result<BTreeSet<Oid>, HistoryProblem>`: every commit reachable from the tips, by an iterative walk that reads each commit with `commit()`, so a missing commit names itself (R-13, F-19).

`src/factory/paths.rs` (crate-private), K-9:

- `fold(&str) -> String`: NFC; each character's lowercase (`char::to_lowercase`), with `ς` as `σ`; NFC again; trailing `.` and ` ` trimmed (R-6).
- `special_fold(&str) -> String`: the name without default-ignorable code points (U+200C to U+200F, U+202A to U+202E, U+206A to U+206F, U+FEFF), cut at its first `:`, folded, and `git~1` taken as `.git` (R-19).
- `check_tree_names(tree, is_root) -> Result<(), PathProblem>` with `pub(crate) enum PathProblem { NotUtf8(Vec<u8>), FoldsAlike(String, String), ManyhandsAlias(String), GitDirectory(String) }`: per validated tree, two entries whose folds are equal are `FoldsAlike` (the two in byte order); a root entry whose special fold is `.manyhands` and that is not `.manyhands` is `ManyhandsAlias`; an entry whose special fold is `.git` is `GitDirectory`. Two paths that fold alike always meet as two entries of one tree, so checking every tree of a commit once covers every path.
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
pub struct GuardPass { pub refs: BTreeMap<String, Oid>, pub new_commits: Vec<Oid>, pub new_tickets: Vec<ItemId>, pub status: String }
pub struct GuardRefusal { pub rule: GuardRule, pub subject: GuardSubject, pub reason: GuardReason }
pub enum GuardRule { Repository, NewCommits, Refs, Origin, Manyhands, Elsewhere, Paths, NewTickets }
pub enum GuardSubject { Repository, Ref(String), Commit(Oid), Object(Oid), Path(String) }
pub fn guard(repository: &Repository, input: &GuardInput<'_>) -> Result<GuardPass, GuardRefusal>;
```

`GuardRule::number(self) -> Option<u8>` gives the RFC's rule number (none for `Repository`); `GuardReason::as_str(self) -> &'static str` gives the snake_case name; `GuardRefusal` implements `Display` as `rule <n>: <subject>: <reason>`, a path shown lossily as UTF-8. `GuardPass.refs` holds every returned ref; `new_commits` are in ID order. `GuardReason`, by rule:

| Rule | Reasons |
| --- | --- |
| Repository | `grafts`, `shallow`, `replace_refs`, `alternates`, `commit_graph`, `missing_object`, `wrong_object_type`, `malformed_tree`, `too_large`, `unreadable` |
| 2, Refs | `invalid_ref`, `repeated_ref`, `not_a_commit`, `given_branch_missing`, `ticket_branch_missing`, `primary_missing`, `given_not_published`, `not_from_given`, `ref_changed`, `too_many_tickets` |
| 1, NewCommits | `author_not_worker`, `committer_not_worker`, `too_many_parents`, `parent_not_allowed`, `time_outside_run`, `too_many_commits`; for K-14: `ticket_unreadable`, `status_not_allowed`, `reserved_field_changed`, `other_ticket_changed` |
| 3, Origin | `no_merge_base`, `several_merge_bases` |
| 6, Paths | `not_utf8`, `folds_alike`, `manyhands_alias`, `git_directory` |
| 4, Manyhands | `ticket_unreadable`, `ticket_not_regular`, `ticket_not_conforming`, `field_problem`, `reserved_field_changed`, `status_not_allowed`, `outside_the_ticket`, `comment_changed`, `comment_not_regular`, `comment_not_conforming`, `comment_author`, `comment_time`, `known_id` |
| 5, Elsewhere | `person_only_file`, `known_id` |
| 7, NewTickets | `known_id`, `not_from_primary`, `no_merge_base`, `several_merge_bases`, `ticket_missing`, `outside_the_new_ticket`, `ticket_not_regular`, `ticket_not_conforming`, `field_problem`, `reserved_field_set`, `closure_set`, `status_reserved`, the `comment_*` reasons, and rule 6's reasons |

A `HistoryProblem` met at any step is reported under `Repository` with its reason and the object as subject (`too_large` with the object when there is one, else the repository), except that a merge base problem in rule 3 or rule 7 is reported under that rule, and `TicketUnreadable` under the rule reading the file. The order (K-15), each step returning its first refusal:

1. `check_repository`. Read every ref under `refs/remotes/<remote>/` once: P (`primary_missing`, under rule 2), the ticket's published branch, and the published set (`reachable` over all of them).
2. **Rule 2.** Each returned name: `Reference::is_valid_name` and under `refs/heads/` (`invalid_ref`), not listed before (`repeated_ref`), naming a commit (`not_a_commit`). S from `given` (`given_branch_missing`), T from `returned` (`ticket_branch_missing`). S reachable from the ticket's published branch (`given_not_published`); T equal to S or descending from it (`not_from_given`). Each other returned ref: `refs/heads/manyhands/ticket/<X>` absent from `given` with `X` parsing as `ItemId` is a new ticket (more than 100: `too_many_tickets`); any other must equal its `given` value (`ref_changed`, subject the ref).
3. **Rule 1.** The new commits: `reachable` from the returned commits, minus the published set (more than 10,000: `too_many_commits`). For each, in ID order: author and committer name and email equal the worker's; at most two parents; each parent new, or reachable from the ticket's published branch, or from P; committer time (`time()`) between `run.began` floored to the second and `run.ended`, inclusive (R-5). Then each new commit's tree through the `Reader` (K-2, K-3).
4. **Rule 3.** B and M by `merge_base`; snapshots of S, T, B and M; for each path in their union, E per K-6; the agent's changes are the paths where T's version is not E, or E is a conflict.
5. **Rule 6.** `check_tree_names` on every tree of T, each once.
6. **Rule 4.** S's `ticket.md` through `ticket_front_matter` and `parse_item` (`ticket_unreadable`, subject its path). T's: present and mode `0o100644` (`ticket_not_regular`); readable (`ticket_unreadable`); `parse_item` as a ticket (`ticket_not_conforming`); no `ticket_fields` problem (`field_problem`); the protected keys (R-7) as S has them (`reserved_field_changed`); the status S's or allowed (R-8, `status_not_allowed`). Then each agent's change under `.manyhands/`, in path order: the ticket's `ticket.md` (already checked); a path `.manyhands/comments/<ID>/<name>.md` absent from S whose name parses as an `ItemId`: mode `0o100644` (`comment_not_regular`), at most 256 KiB, `parse_item` as a comment and `validate_context` with T's `ticket.md` and every comment of the folder at T, none of whose problems names it (`comment_not_conforming`), `created_by` equal to the worker's `text()` (`comment_author`), `created_at` within the run (`comment_time`), its ID unknown (K-13, `known_id`); a path of the folder present in S (`comment_changed`); anything else (`outside_the_ticket`).
7. **Rule 5.** Each agent's change outside `.manyhands/`: a part for which `is_special` is true for `.gitattributes` or `.gitmodules` (`person_only_file`); a path under `docs/` whose blob starts with `---` and whose front matter has `manyhands_managed: true` (at most 256 KiB, read whole, R-23) and an `id` that differs from the `id` of the same path at S and is known (`known_id`).
8. **Rule 7.** Each new ticket, in ID order: its ID known (K-13) or the name of a local or published `manyhands/ticket/` or `manyhands/document/` branch (`known_id`); a new commit reachable from its tip with a parent that is neither new nor reachable from P (`not_from_primary`); its merge base with P (`no_merge_base`, `several_merge_bases`); `check_tree_names` on its tip's trees; its own `ticket.md` at the tip (`ticket_missing`); each path where the tip's version differs from the base's must be that `ticket.md`, added, or an added file in its own comment folder (`outside_the_new_ticket`); the `ticket.md` regular (`ticket_not_regular`), readable, conforming (`ticket_not_conforming`), with no field problem (`field_problem`), no key for which `is_reserved_field` is true (`reserved_field_set`), no `closed_at` or `closed_by` (`closure_set`), and an unreserved status (`status_reserved`); each comment as in rule 4.
9. **K-14** (reported under rule 1, subject the commit). For each new commit, in ID order, the entries of its `.manyhands/tickets/` tree (skipped when that tree's ID equals S's or P's): the assigned ticket's `ticket.md`, when present, readable (`ticket_unreadable`), with an allowed status (`status_not_allowed`) and the protected keys as S has them (`reserved_field_changed`); a new ticket's, when present, readable, with no reserved field and no closure key (`reserved_field_changed`) and no reserved status (`status_not_allowed`); any other ticket folder's `ticket.md` version equal to S's or P's at that path, absent included (`other_ticket_changed`).
10. Pass: the returned refs, the new commits, the new tickets' IDs and T's status.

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

1. `check_repository`. The ticket's published branch (`refs/remotes/<remote>/manyhands/ticket/<ID>`) must exist and be T or an ancestor of T (`behind_published`).
2. Every commit reachable from T (`reachable`, R-9), and for each: its status (Part A; an unreadable file is no status), whether it sets its status and whether it changes it (K-18), and whether it is a person's change (`!records.published_by_factory(c)` and `!is_factory_address(author email)`).
3. **Step 1.** Candidates: person's changes with `records.seen_from_remote(c)` that set the approval status. None: `no_approval`. For each pair, `is_ancestor` one way or the other, or `concurrent_approvals` with the later in ID order. A is the candidate every other one is an ancestor of; `approver` is its author as `Name <email>`.
4. **Step 2.** The first commit, in ID order, that is a person's change, changes its status to a value other than the approval status, is not A and is not an ancestor of A: `revoked`.
5. **Step 5.** `workflow.close_status()` is `None`: `no_close_action`. T's status differs from it: `not_close_status`.
6. **Step 3.** From T, follow every parent whose status is the close status; the commits reached that have no such parent are the setters (R-14). Each must have `records.run_began_at(c)` equal to the approval status (`close_not_from_approved_run`) and A as an ancestor (`close_before_approval`).
7. **Step 4.** Part D.
8. Holds: A and its author.

## Part D: The File-By-File Merge And Step 4

`src/factory/merge.rs` (crate-private): `merge_snapshots(reader, base: &Snapshot, ours: &Snapshot, theirs: &Snapshot) -> Result<Snapshot, MergeProblem>` with `enum MergeProblem { Conflict(Vec<u8>), History(HistoryProblem) }`. For each path in the union, with `b`, `o` and `t` its three versions:

- `o == t`: `o`. `o == b`: `t`. `t == b`: `o`.
- All three present with modes `0o100644` or `0o100755`, and the modes resolvable (equal, or one side equal to the base's, which takes the other's): the content by blob IDs first (ours' ID equal to the base's gives theirs', and the reverse); when both blob IDs differ from the base's and each other, `file_merge` of the three blobs, each at most 16 MiB (else a conflict, R-24); when it is automergeable, its content hashed as a blob with `Oid::hash_object` (nothing is written), in the resolved mode; otherwise a conflict.
- Anything else (added on both sides with different content, changed on one side and removed on the other, symbolic links or submodules changed on both sides, a mode clash): a conflict.

`file_merge(base: &[u8], ours: &[u8], theirs: &[u8]) -> Result<Option<Vec<u8>>, HistoryProblem>` is the Cycle's one `unsafe` block: `git_merge_file` over three `git_merge_file_input`s initialised by `git_merge_file_input_init`, default options; `None` when not automergeable; the content copied out, empty when libgit2's pointer is null; the result always freed (R-16, F-18).

Step 4 (K-19): B by `merge_base(T, P)`; when A is B or `is_ancestor(B, A)`, X is A's snapshot; otherwise `merge_snapshots` over the snapshot of `merge_base(A, B)`, A's and B's (`merge_conflict` with the path). Then T's snapshot is compared with X's. A path `.manyhands/comments/<ID>/<name>.md`, whose name parses as an `ItemId` and whose blob, at most 256 KiB, parses as a comment of the ticket, is left out on whichever side has it so. The ticket's `ticket.md`: the same mode on both sides, and then equal versions match; otherwise, when both blobs can be read (a merged one cannot: it was only hashed) and parse through `front_matter` and `parse_item`, their raw mappings without `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since`, a null equal to an absent key (R-22), must be equal and their bodies equal; otherwise they differ. Every other path matches only on an equal version. The first path in byte order that differs is `content_changed`. Last, `merge_snapshots` over the snapshot of `merge_base(T, P)`, T's and P's must have no conflict (`close_conflict` with the path, decision 6).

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
- R-5. **The committer's time only, inclusive, to the second**, with the run's start floored, as the RFC's "a commit time within the run" says. Cost if wrong: none for safety; an author time carried by a cherry-pick passes.
- R-6. **NFC through `icu_normalizer`**, already built, without its default features (F-14); lowercase character by character, with final sigma as sigma, not full case folding. Cost if wrong: names equal only under full case folding (`ß` and `ss`) are not caught.
- R-7. **The protected keys** of the ticket's `ticket.md`, compared raw against S per key, a null equal to an absent key (R-22): `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and every `reserved_fields` entry. `priority` is protected only when the workflow reserves it, as the RFC's example does. Cost if wrong: a workflow that wants `priority` fixed must reserve it.
- R-8. **An allowed status** is S's, or one in the agent's `may_set` for which `is_reserved_status` is false. `may_set` is used as given, and the caller passes the definition of a valid `AgentEntry` (F-2). Cost if wrong: none for safety, since a reserved status in an unchecked `may_set` is still refused.
- R-9. **The approval check reads every commit reachable from T**, so a revocation reached through another branch is still seen. Cost if wrong: on a long history the check reads one path per commit, milliseconds per thousand commits.
- R-10. **Known IDs** as K-13. Cost if wrong: an ID only another clone's index knows is not caught; the caller's index is the dispatcher's own.
- R-11. **The desktop calls the library's rule**, keeping its behaviour. Cost if wrong: one more file touched in this Cycle.
- R-12. **The PRD goes to 0.4**, with a changelog entry for this Cycle's two notes, as Cycle 04 took it to 0.3 (F-22). Cost if wrong: one more PRD edit.
- R-13. **Exact reachability** for the published set, the new commits and the approval walk, by reading each commit, not a revwalk that hides refs (F-19). Cost if wrong: every check walks the published history once; a repository of many thousand commits costs a second or so.
- R-14. **Step 3 follows every parent** that carries the close status, so every setter must qualify. Cost if wrong: a merge of two lines that each set the close status needs both to have come from an approved run.
- R-15. **A path is looked up a level at a time** over validated trees, an absent entry being `None` and any read failure an error. Cost if wrong: none; slower than `get_path` by a linear scan per level.
- R-16. **The file merge calls `libgit2_sys::git_merge_file`** with a null check, since `git2`'s `MergeFileResult::content` is unsound on an empty result (F-18), and decides content by blob IDs before calling it. Cost if wrong: one `unsafe` block to review.
- R-17. **The fixture**: a fresh repository per row, a reopened handle after a removal, an `Index` fed by `Repository::blob`, raw trees and commits by `Odb::write` (F-8, F-13, F-17). Cost if wrong: slower tests.
- R-18. **The bounds** of K-3. Cost if wrong: a repository with deeper trees, longer paths, more than 2,000,000 tree entries, or a run with more commits or tickets is refused until the bounds move.
- R-19. **The special fold's aliases**: Git's HFS+ ignorable code points, an NTFS stream suffix and `git~1`. Cost if wrong: an alias on another file system is not caught for special names.
- R-20. **The guard reads the published refs once, at its start**, so its answer is about one state of them. Cost if wrong: a poll between the read and the answer is not seen; obligation 5 on Cycle 06 holds the lock.
- R-21. **A status is `Value::as_str`**, which reads through a YAML tag, as `parse_item` does. Cost if wrong: none for safety.
- R-22. **A null equals an absent key** wherever raw keys are compared, as `ticket_fields` reads them. Cost if wrong: a null that a tool writes for an absent key is not a change.
- R-23. **A managed document** is a changed blob under `docs/` that starts with `---` and whose front matter has `manyhands_managed: true`; it is read whole up to 256 KiB, larger is `too_large`. Cost if wrong: a managed document over 256 KiB changed on a ticket branch is refused.
- R-24. **Step 4 merges files of at most 16 MiB**; a larger file changed on both sides is a conflict. Cost if wrong: such a file voids the approval.
- R-25. **IDs order the walks' answers**: new commits, `concurrent_approvals` and `revoked` name the first commit in ID order, so an answer does not depend on commit times. Cost if wrong: none for safety.

## Known Limits

The Cycle document's Known Limits.

## Unverified

- That `find_tree` and iteration read a tree written by `Odb::write` with a `.git` entry and out of order (F-13); Task 3's malformed-tree rows show it.
- That `git_merge_file` with default options neither reads attributes nor writes objects (F-10); Task 8's `merge=union` row and an object count before and after show it.
- That `read_header` answers for a packed object without inflating it; the bounds rows of Task 3 show the refusal comes before a read.

## Design Checkpoint Obligations

None. The security-focused review (plan Task 9) is the extra gate: its findings go through the fix loop before the final review.

## Alternatives Rejected

- **The net effect only**: decision 1.
- **libgit2's tree merge with attributes shut out**: decision 2.
- **The first-seen order for "later"**: decision 3.
- **The RFC's literal rule 3**: decision 5.
- **Leaving the close's merge to the close**: decision 6.
- **`MergeFileResult::content`**: unsound on an empty result (R-16).
- **A revwalk that hides the published refs**: its date heuristic (R-13).
- **Full path lists for rule 6**: names are checked per tree, which bounds the work by the trees, not the paths (Part A).
- **A refusal per rule collected into a list**: the first is enough to flag the ticket, and a fixed order makes the answer stable.
- **`unicode-normalization`**: a new crate, where `icu_normalizer` is already built.

## Risks

- **The guard is the boundary.** A fault publishes or merges unapproved work. Every rule and every attack is a table row shown red first, and plan Task 9's reviewer is briefed to construct a run that passes but should not, and an approval that holds but should not.
- **Libgit2 behaviour read from source, not run** (Unverified). Each is pinned by a test before the code relies on it.
- **The obligations on Cycle 06.** The checks are only as good as their inputs; the Cycle document lists eight obligations, which Cycle 06's planning must carry.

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
