---
id: 01M967SMAK6TGK2GFHE5EBN1R8
title: 'Wave 07 Cycle 05 Design: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05 Design: The Guard And The Approval Check

Cycle document: [Wave 07 Cycle 05](../Cycles/wave-07-cycle-05-guard-and-approval-check.md). Plan: [implementation plan](2026-12-06-wave-07-cycle-05-guard-and-approval-check-implementation.md). Ticket: vh-j4qek (`01M91AM5Y32PZEESZFJ7P4NAG4`).

Status: **draft**, revision 1, not yet independently reviewed.

## Intent And Approval Boundary

This design says how the Cycle document's Required Contract (K-1 to K-16) is built: the library types and functions, the order of the checks, the file-by-file merge, and the tests that prove them. The Cycle document's contract and the owner's decisions bind it; where the two differ, the Cycle document wins and the difference is a defect to fix. Rulings (R-n) are this design's engineering choices inside the contract, each with its cost if wrong.

## Conventions

- S, T, P, B and M are the RFC's: S the ticket branch's commit the worker was given, T the worker's tip of that branch, P the published primary's tip, B the merge base of T and P, M the merge base of S and B.
- A **version** of a path at a commit is its entry's object ID and mode, or its absence. A **snapshot** is a commit's whole tree as a map from path (bytes) to version, files and submodule entries only.
- **Raw front matter** is the YAML mapping `canonical::front_matter` returns for a file's text, before any field is read.
- File and line citations on main are at `ac23210e`; citations of `src/factory/` are at Cycle 04's `de4668f9`. Task 0 re-checks every one after Cycle 04 has merged.

## Baseline Facts

F-1. Cycle 04's workflow (`src/factory/workflow.rs`): `pub struct Workflow { pub statuses, pub approval: String, pub reserved_statuses, pub reserved_fields, pub serves, pub queues, pub actions: BTreeMap<String, Action> }` (`:65-73`), with `is_reserved_status(&self, &str) -> bool` (the approval status or `reserved_statuses`), `is_reserved_field(&self, &str) -> bool` (`queue`, `assignee`, `worker`, `worker_since` from `ALWAYS_RESERVED_FIELDS` at `:25`, or `reserved_fields`), `action_for(&self, &str) -> Option<Action>` and `close_status(&self) -> Option<&str>` (`:77-96`). `pub fn parse_workflow(path: &str, text: &str) -> Result<Workflow, Vec<DefinitionProblem>>` (`:119`). A valid workflow attaches `close` to at most one status and never to a reserved one.

F-2. Cycle 04's agent (`src/factory/agent.rs`): `pub struct AgentDefinition { pub name, pub harness, pub model, pub may_set: Vec<String>, pub take, pub prompt }` (`:20-28`); an empty `may_set` lets the agent set no status. `pub fn parse_agent(path, text) -> Result<AgentDefinition, Vec<DefinitionProblem>>` (`:61`) does not cross-check `may_set` against a workflow; `AgentEntry::is_valid` does.

F-3. `src/factory/mod.rs` declares private modules and re-exports their public items (`:7-43`); each `x_tests.rs` is attached as `#[cfg(test)] mod x_tests;` (`:56-75`) and reaches the module through `super::`. `read_tests.rs` has `REGULAR` (`:8`) and `commit(entries) -> (TempDir, Repository, Oid)` (`:49`), which makes one parentless commit signed `Test <test@example.com>`.

F-4. Item files (`src/canonical.rs`): a ticket is `.manyhands/tickets/<ID>/ticket.md` and a comment `.manyhands/comments/<item ID>/<comment ID>.md` (`classify_canonical_path`, `:844`, arms `:906-908`). `pub fn parse_item(path: &Path, source: &str) -> Result<CanonicalItem, ValidationProblem>` (`:518`) is pure, checks the path and the text, and returns the first problem. `pub(crate) fn front_matter(source: &str) -> Option<Mapping>` (`:600`) parses the front matter leniently. `pub fn validate_context(...)` (`:608`) adds the cross-item checks, a comment's parent among them. `ItemId` derives `Ord` (`:23-24`). `Ticket` (`:181-192`) keeps `slug`, `parent`, `deps` and the five field keys in `unknown`; `Comment` (`:476-487`) has `created_at: OffsetDateTime` (UTC) and `created_by: Option<String>`, any non-empty text without NUL.

F-5. Cycle 01's fields (`src/canonical/fields.rs`): `pub fn ticket_fields(&Ticket) -> TicketFields` (`:65`), whose `problems` are `FieldProblemCode`s (`:37`); a field problem leaves the ticket conforming and the field absent. `pub fn is_valid_identity(&str) -> bool` (`:125`). The ticket keys Manyhands owns are `TICKET_KEYS` (`src/canonical/metadata.rs:83`).

F-6. The desktop's rule (`src/desktop/model/edit/fields.rs`): private `NOT_A_PERSON = "@manyhands.invalid"` (`:51`) and `fn is_person(identity) -> bool` (`:54-60`), true for a valid identity whose address, lowercased, does not end in `@manyhands.invalid`; used by the assignee suggestions (`:239`) and pinned by `queue_and_assignee_suggestions_follow_their_rules` (`fields_tests.rs:141`) and `identities_are_suggested_from_every_ticket` (`:217`).

F-7. The nearest existing proof over history is `src/repository/context_retirement/proof.rs`: `ProofRefusal { …, MissingObject, ShallowHistory, UnrelatedHistory, MultipleMergeBases, ContentMismatch }` (`:16-24`); `preservation` refuses on `is_shallow()` and requires exactly one entry from `merge_bases`, mapping `NotFound` to unrelated history (`:27-55`); `entries` (`:165`) walks a commit's trees and maps any failure to `MissingObject`.

F-8. Existing fixtures each do part of what the tables need: `closure/test_support.rs:62` `tree_commit` writes any mode through an `Index`; `item_merges_tests.rs` `Fixture::commit` takes several parents and a time; none sets an author different from the committer.

F-9. libgit2 1.9.7, vendored by `libgit2-sys` 0.18.8 (`Cargo.lock`), chooses a merge driver for a conflicting path by `git_attr_get(&value, repo, 0, path, "merge")` (`merge_driver.c:376`). That reads `$GIT_DIR/info/attributes`, the working tree's `.gitattributes`, the index, `core.attributesFile` and the system file. `merge=union` resolves a conflict silently; `-merge` or `binary` always conflicts. `git2` 0.20.4's `MergeOptions` has no option that stops the lookup; `file_favor` changes every conflict's result.

F-10. `Repository::merge_file_from_index(&self, ancestor: &IndexEntry, ours: &IndexEntry, theirs: &IndexEntry, opts: Option<&mut MergeFileOptions>) -> Result<MergeFileResult, Error>` (`git2` `repo.rs:2573`) reads the three blobs and runs libgit2's text merge (`merge_file.c`), with no attribute or driver; binary input is not automergeable. `MergeFileResult` has `is_automergeable`, `mode` and `content` (`merge.rs:359-383`). (`MergeOptions::skip_reuc` sets the fail-on-conflict flag, a `git2` bug; nothing here uses `MergeOptions`.)

F-11. libgit2 reads a commit-graph file whenever `objects/info/commit-graph` exists, with no configuration gate (`odb.c:751-752`), and a revwalk or merge-base takes a commit's parents from it without reading the commit (`commit_list.c`, `git_commit_list_parse`). Grafts and shallow apply only when a commit object is parsed (`commit.c:562-563`), not to revwalks or merge bases. Replace refs are never honoured. `objects/info/alternates` is always read; `GIT_ALTERNATE_OBJECT_DIRECTORIES` only for a repository opened from the environment. `Repository::is_shallow` exists (`repo.rs:437`).

F-12. `git_merge_base` returns the newest of several merge bases by commit time (`merge.c:265-279`, `:555`); `Repository::merge_bases` (`repo.rs:2538`) returns all of them; no base is `ErrorCode::NotFound`. `merge_commits` merges unrelated histories against an empty tree without an error (`merge_annotated_commits` in `merge.c`).

F-13. libgit2's tree builder and index refuse an entry named `.git` in any case (`tree.c:57-62`, `GIT_PATH_REJECT_DOT_GIT`), and commit creation checks that the tree and parents exist (`commit.c:96-101`). `Odb::write` checks neither.

F-14. `icu_normalizer` 2.3.0 is in `Cargo.lock` (`:3947`) through `idna_adapter` 1.2.2, `idna` and `url`, which `git2` uses; its default features include `compiled_data`. `ComposingNormalizerBorrowed::new_nfc()` (`lib.rs:2866`) and `normalize(&self, &str) -> Cow<str>` (`:1499`). A direct dependency on it adds no crate to the lock.

F-15. A Manyhands ticket create branches from the primary checkout's HEAD (`src/repository.rs:2746-2753`) and commits only on the new branch. Manyhands' private refs are `refs/manyhands/closures/<operation>` during a close and `refs/manyhands/setups/<setup>/base` during setup; neither arises in a worker's local-only clone, where close refuses (Cycle 03).

F-16. Cycle 04's tests read two example blocks out of the RFC by their opening lines: the workflow block (`workflow_tests.rs:23`) and the first agent block (`agent_tests.rs:687`, `:696`).

## Part A: Shared Pieces

`src/factory/identity.rs`:

- `pub const FACTORY_DOMAIN: &str = "manyhands.invalid"`, `pub const FACTORY_EMAIL: &str = "noreply@manyhands.invalid"`, `pub const DISPATCHER_NAME: &str = "Manyhands Factory"`.
- `pub struct FactoryIdentity { pub name: String, pub email: String }` with `pub fn worker(name: &str) -> FactoryIdentity` (`name`, `FACTORY_EMAIL`), `pub fn dispatcher() -> FactoryIdentity` and `pub fn text(&self) -> String` (`Name <email>`).
- `pub fn is_factory_address(email: &str) -> bool`: the text after the last `@`, compared ASCII case-insensitively, equals `FACTORY_DOMAIN` (K-11).
- The desktop's `is_person` keeps its signature and its behaviour and calls `is_factory_address` on the address; `NOT_A_PERSON` goes (R-11).

`src/factory/history.rs` (crate-private):

- `pub(crate) enum HistoryProblem { Grafts, Shallow, ReplaceRefs, Alternates, CommitGraph, MissingObject(Oid), NoMergeBase(Oid, Oid), SeveralMergeBases(Oid, Oid), Unreadable(String) }`.
- `check_repository(&Repository) -> Result<(), HistoryProblem>` (K-1): `is_shallow()`; `info/grafts` under `path()` or `commondir()`; any reference matching `refs/replace/*`; `objects/info/alternates`, `objects/info/commit-graph` and `objects/info/commit-graphs` under `commondir()`.
- `type Snapshot = BTreeMap<Vec<u8>, Version>` with `struct Version { oid: Oid, mode: i32 }`; `snapshot(&Repository, commit: Oid) -> Result<Snapshot, HistoryProblem>` walks the commit's tree with `find_tree`, and checks each blob with `Odb::exists` (R-3); a submodule entry (mode `0o160000`) is recorded and not followed.
- `merge_base(&Repository, a, b) -> Result<Oid, HistoryProblem>` through `merge_bases`, requiring exactly one (R-2).
- `ticket_front_matter(&Repository, commit, &ItemId) -> Result<Option<Mapping>, HistoryProblem>`: the raw front matter of the ticket's `ticket.md` at a commit, `None` when absent, not a blob, not UTF-8 or not parseable; and `status_of(&Mapping) -> Option<String>`, the `status` key when it is a YAML string.
- `is_ancestor(&Repository, ancestor, commit) -> Result<bool, HistoryProblem>`: equal, or `graph_descendant_of`. Safe only after `check_repository` (F-11).
- Any `git2` error becomes `MissingObject` when its code is `NotFound` and `Unreadable` otherwise.

`src/factory/paths.rs` (crate-private), K-8:

- `fold_part(&str) -> String`: NFC, then lowercase (`str::to_lowercase`), then NFC again, then trailing `.` and ` ` trimmed.
- `check_paths(snapshot: &Snapshot) -> Result<(), PathProblem>` with `pub(crate) enum PathProblem { NotUtf8(Vec<u8>), FoldsAlike(String, String), ManyhandsAlias(String), GitDirectory(String) }`: every path and every folder that holds one is folded part by part; two different originals with one fold are `FoldsAlike` (the two in byte order); a first part that folds to `.manyhands` but is not `.manyhands` is `ManyhandsAlias`; any part that folds to `.git` is `GitDirectory`.

## Part B: The Guard

`src/factory/guard.rs`, public:

```rust
pub struct RunWindow { pub began: OffsetDateTime, pub ended: OffsetDateTime }
pub struct GuardInput<'a> {
    pub ticket: &'a ItemId,
    pub remote: &'a str,
    pub primary: &'a str,
    pub given: &'a BTreeMap<String, Oid>,
    pub returned: &'a BTreeMap<String, Oid>,
    pub worker: &'a FactoryIdentity,
    pub run: RunWindow,
    pub workflow: &'a Workflow,
    pub agent: &'a AgentDefinition,
    pub known_ids: &'a BTreeSet<ItemId>,
}
pub struct GuardPass { pub new_commits: Vec<Oid>, pub new_tickets: Vec<ItemId>, pub status: String }
pub struct GuardRefusal { pub rule: GuardRule, pub subject: GuardSubject, pub reason: GuardReason }
pub enum GuardRule { Repository, NewCommits, Refs, Origin, Manyhands, Elsewhere, Paths, NewTickets }
pub enum GuardSubject { Repository, Ref(String), Commit(Oid), Path(String) }
pub fn guard(repository: &Repository, input: &GuardInput<'_>) -> Result<GuardPass, GuardRefusal>;
```

`GuardRule::number(self) -> Option<u8>` gives the RFC's rule number (none for `Repository`); `GuardReason::as_str(self) -> &'static str` gives the snake_case name; `GuardRefusal` implements `Display` as `rule <n>: <subject>: <reason>`. A path subject is shown lossily as UTF-8. `GuardReason`, by rule:

| Rule | Reasons |
| --- | --- |
| Repository | `grafts`, `shallow`, `replace_refs`, `alternates`, `commit_graph`, `missing_object`, `unreadable` |
| 2, Refs | `given_branch_missing`, `ticket_branch_missing`, `primary_missing`, `ref_changed` |
| 1, NewCommits | `author_not_worker`, `committer_not_worker`, `too_many_parents`, `parent_not_allowed`, `time_outside_run`, `missing_object`, `ticket_unreadable`, `status_not_allowed`, `reserved_field_changed` |
| 3, Origin | `no_merge_base`, `several_merge_bases` |
| 6, Paths | `not_utf8`, `folds_alike`, `manyhands_alias`, `git_directory` |
| 4, Manyhands | `outside_the_ticket`, `ticket_not_regular`, `ticket_not_conforming`, `field_problem`, `status_not_allowed`, `reserved_field_changed`, `comment_changed`, `comment_not_regular`, `comment_not_conforming`, `comment_author`, `comment_time` |
| 5, Elsewhere | `person_only_file` |
| 7, NewTickets | `known_id`, `not_from_primary`, `no_merge_base`, `several_merge_bases`, `outside_the_new_ticket`, plus rule 4's `ticket_*`, `field_problem` and `comment_*` reasons, `factory_field_set`, `status_reserved` and rule 6's reasons |

The order (K-10), each step on the first failure returning its refusal:

1. `check_repository` (subject `Repository`).
2. **Rule 2.** S from `given["refs/heads/manyhands/ticket/<ID>"]` (`given_branch_missing`), T from `returned` (`ticket_branch_missing`), P from `refs/remotes/<remote>/<primary>` (`primary_missing`). Each other returned ref: a `refs/heads/manyhands/ticket/<X>` absent from `given`, with `X` a valid `ItemId`, is a new ticket; any other must equal its `given` value (`ref_changed`, subject the ref).
3. **Rule 1.** A revwalk pushes every returned commit and hides every ref under `refs/remotes/<remote>/`; its commits, in the walk's order, are the new commits. For each: author and committer name and email equal the worker's; at most two parents; each parent new, or reachable from `refs/remotes/<remote>/manyhands/ticket/<ID>` when that exists, or from P (`is_ancestor`); `author().when()` and `time()` seconds between `run.began` (floored to the second) and `run.ended`, inclusive. Then each new commit's tree is walked once with a shared set of seen trees and blobs (`missing_object`). Then decision 1: each new commit reachable from T (`is_ancestor(c, T)`) must have `ticket_front_matter` (`ticket_unreadable`), a status S's or allowed (R-8, `status_not_allowed`) and the protected keys (R-7) equal to S's raw values (`reserved_field_changed`); each new commit reachable from a new ticket's tip and not from T that holds that ticket's `ticket.md` must parse, with no reserved status and none of K-9's keys (`ticket_unreadable`, `status_not_allowed`, `reserved_field_changed`).
4. **Rule 3.** B and M by `merge_base` (`no_merge_base`, `several_merge_bases`); snapshots of S, T, B and M; for each path in their union, E per K-5; the agent's changes are the paths where T's version is not E, or E is a conflict.
5. **Rule 6.** `check_paths` on T's snapshot.
6. **Rule 4.** Each agent's change under `.manyhands/`, in path order. The ticket's `ticket.md` must be present in T with mode `0o100644` (`ticket_not_regular`), parse through `parse_item` as a ticket (`ticket_not_conforming`), have no `ticket_fields` problem (`field_problem`), and pass the status and protected-key checks against S's raw front matter. A path in `.manyhands/comments/<ID>/` must be absent from S (`comment_changed`), mode `0o100644` (`comment_not_regular`), parse as a comment and pass `validate_context` with the ticket and every comment of the folder at T, none of whose problems names it (`comment_not_conforming`), with `created_by` equal to the worker's `text()` (`comment_author`) and `created_at` within the run (`comment_time`). Anything else is `outside_the_ticket`.
7. **Rule 5.** Each agent's change outside `.manyhands/` whose last part folds to `.gitattributes` or `.gitmodules` is `person_only_file`.
8. **Rule 7.** Each new ticket, in ID order: `known_id` (K-9's places; R-10); `not_from_primary` when a new commit reachable from its tip has a parent that is neither new nor reachable from P; its merge base with P (`no_merge_base`, `several_merge_bases`); its snapshot through `check_paths`; then each path where its tip's version differs from the base's must be its own `ticket.md`, added, or an added file in its own comment folder (`outside_the_new_ticket`), the `ticket.md` checked as in rule 4 but with K-9's absent keys (`factory_field_set`) and an unreserved status (`status_reserved`), and each comment as in rule 4.
9. Pass: the new commits, the new tickets' IDs and T's status.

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
    pub tip: Oid,
    pub primary: Oid,
    pub workflow: &'a Workflow,
    pub records: &'a dyn FactoryRecords,
}
pub struct ApprovalHolds { pub approval: Oid, pub approver: String }
pub struct ApprovalVoid { pub step: Option<u8>, pub reason: ApprovalReason, pub commit: Option<Oid>, pub path: Option<String> }
pub fn approval_check(repository: &Repository, input: &ApprovalInput<'_>) -> Result<ApprovalHolds, ApprovalVoid>;
```

`ApprovalReason` (with `as_str`, and `Display` on `ApprovalVoid`): `grafts`, `shallow`, `replace_refs`, `alternates`, `commit_graph`, `missing_object`, `unreadable` (step none); `no_approval`, `concurrent_approvals` (step 1); `revoked` (step 2); `no_close_action`, `not_close_status` (step 5); `close_not_from_approved_run`, `close_before_approval` (step 3); `no_merge_base`, `several_merge_bases`, `merge_conflict`, `content_changed` (step 4).

The order (K-16):

1. `check_repository`.
2. A revwalk from T over every commit (R-9). For each commit: its status (Part A), whether it sets its status (its status is `Some` and no parent's equals it), whether it changes its status (no parent's equals it, `None` included; a root commit changes it when its status is `Some`), and whether it is a person's change (`!records.published_by_factory(c)` and `!is_factory_address(author email)`).
3. **Step 1.** Candidates: person's changes with `records.seen_from_remote(c)` that set the approval status. None: `no_approval`. For each pair, `is_ancestor` one way or the other, or `concurrent_approvals` with the second's commit. A is the candidate every other one is an ancestor of; `approver` is its author as `Name <email>`.
4. **Step 2.** The first commit, in the walk's order, that is a person's change, changes its status to a value other than the approval status, is not A and is not an ancestor of A: `revoked`.
5. **Step 5.** `workflow.close_status()` is `None`: `no_close_action`. T's status differs from it: `not_close_status`.
6. **Step 3.** From T, follow every parent whose status is the close status; the commits reached that have no such parent are the setters. Each must have `records.run_began_at(c)` equal to the approval status (`close_not_from_approved_run`) and A as an ancestor (`close_before_approval`).
7. **Step 4.** Part D.
8. Holds: A and its author.

## Part D: The File-By-File Merge And Step 4

`src/factory/merge.rs` (crate-private): `merge_snapshots(&Repository, base: &Snapshot, ours: &Snapshot, theirs: &Snapshot) -> Result<Snapshot, MergeProblem>` with `enum MergeProblem { Conflict(Vec<u8>), History(HistoryProblem) }`. For each path in the union, with `b`, `o` and `t` its three versions:

- `o == t`: `o`. `o == b`: `t`. `t == b`: `o`.
- All three present, every mode `0o100644` or `0o100755`, and the modes resolvable (equal, or one side equal to the base's, which takes the other's): `merge_file_from_index` over the three blobs with default `MergeFileOptions`; when automergeable, the result's content, hashed as a blob with `Oid::hash_object` (nothing is written), in the resolved mode; otherwise a conflict.
- Anything else (added on both sides with different content, changed on one side and removed on the other, symbolic links or submodules changed on both sides, a mode clash): a conflict.

Step 4 (K-15): B by `merge_base(T, P)`; when A is B or `is_ancestor(B, A)`, X is A's snapshot; otherwise `merge_snapshots` over the snapshot of `merge_base(A, B)`, A's and B's (`merge_conflict` with the path). Then T's snapshot is compared with X's, both without the paths under `.manyhands/comments/<ID>/`. The ticket's `ticket.md`: equal versions match; otherwise, when both blobs are UTF-8 and parse through `front_matter` and `parse_item`, their raw mappings without `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since` must be equal and their bodies equal; otherwise they differ. Every other path matches only on an equal version. The first path in byte order that differs is `content_changed`.

## Part E: The Library Surface

`src/factory/mod.rs` adds `mod approval; mod guard; mod history; mod identity; mod merge; mod paths;` and re-exports `approval::{ApprovalHolds, ApprovalInput, ApprovalReason, ApprovalVoid, FactoryRecords, approval_check}`, `guard::{GuardInput, GuardPass, GuardReason, GuardRefusal, GuardRule, GuardSubject, RunWindow, guard}` and `identity::{DISPATCHER_NAME, FACTORY_DOMAIN, FACTORY_EMAIL, FactoryIdentity, is_factory_address}`. `Cargo.toml` gains `icu_normalizer = "2.3"`, by `cargo add` (R-6).

## Testing

Library unit tests only, each table-driven, over local `git2` repositories in temporary directories with fixed times; no clock, no sleep, no network, no CLI. Nothing here touches a path in AGENTS.md's SSH table, so the gate is the static gates and the fast tier.

- **The fixture**, `src/factory/history_fixture.rs` (`#[cfg(test)]`): a `World` holding a `TempDir` and a `Repository`; `commit(&CommitSpec) -> Oid`, which writes the commit with `Odb::write` so that any author, committer, times and parents are possible (F-13), from a base commit's tree plus edits (`(path, Some((bytes, mode)))` or `(path, None)`), built through an `Index` like `tree_commit` (F-8); `raw_tree(entries) -> Oid`, which writes a tree with `Odb::write` in Git's entry order, for names an `Index` refuses; `set_ref`; `remove_object` (deletes a loose object's file); `plant(path, bytes)` (a file under the Git directory); text builders for a ticket and a comment; the RFC's workflow statuses as a fixed workflow text, and agents built by `parse_agent`.
- **Tables:** `identity_tests`, `paths_tests`, `history_tests`, `merge_tests`, `guard_tests` (one table per rule, the attack table, a clean pass) and `approval_tests` (steps 1 to 3 and 5, step 4, and `merge=union` planted in the clone's `info/attributes` and working tree).
- **Every row is shown red** once before its code passes it (plan Global Constraints).

## Named Edits To Pre-Existing Tests

None. The evidence for the claim: no test pins the crate's dependencies or `src/factory/`'s module list; the desktop's two tests of F-6 pin `is_person`'s behaviour, which does not change, and run unchanged in Task 1; Cycle 04's tests read the RFC's example blocks (F-16), which the amendments leave alone; nothing else reads the RFC or PRD text. A test that fails anyway is logged as E-1 onward in the ledger with its reason, under the owner's test-edit approval.

## Document Amendments

- D-1. **Implementation Queues RFC, "The guard"**: a dated amendment after the section, recording decision 1 (every new commit's status and reserved fields), K-5's E (an "ours" merge is the agent's change), K-1's commit-graph refusal and single merge bases, the comment folder's path, "regular" as mode `100644`, `.git` parts and `.gitattributes` and `.gitmodules` at any depth, and the order of the checks. No example block changes (F-16).
- D-2. **Implementation Queues RFC, "The approval check"**: a dated amendment after the section, recording decision 2 (step 4's merge), decision 3 (steps 1 and 2), step 3's setters after A, the order 1, 2, 5, 3, 4, and that the check reads whether a commit was seen from the remote, not the order.
- D-3. **Implementation Queues PRD**: an amendment note under `MH-DISPATCH-003` (its third clause is judged on the run's net result, RFC decision 7; decision 1) and under `MH-WORKFLOW-002` (a clean merge of the primary keeps an approval when it merges file by file without renames; decision 2), in the form Cycle 04 used. Whether the PRD's version and changelog move is settled at Task 0 with what Cycle 04 did (R-12).

## Rulings

- R-1. **Commit-graph files refuse** (K-1), as grafts do: libgit2 trusts them without reading the commits (F-11). Cost if wrong: a person's `git gc` in the dispatcher's clone stops the factory until the file is removed.
- R-2. **Exactly one merge base** (K-1), as `context_retirement::proof` requires (F-7), since libgit2 picks one of several by commit time, which a worker chooses (F-12). Cost if wrong: a criss-cross history between a ticket branch and the primary refuses every run and voids every approval on it until a person merges.
- R-3. **Objects are checked with `Odb::exists`** on blobs and `find_tree` on trees, each once per check. Cost if wrong: a corrupt object that exists passes; reading every blob's content would cost far more.
- R-4. **"Regular" is mode `100644`** for `ticket.md` and comments. Cost if wrong: an agent that marks its ticket executable is refused.
- R-5. **Commit times are inclusive, to the second**, with the run's start floored. Cost if wrong: a commit in the run's first second could be refused.
- R-6. **NFC through `icu_normalizer`**, already built (F-14); lowercasing by `str::to_lowercase`, not full case folding. Cost if wrong: two names equal only under full case folding (`ß` and `ss`) are not caught.
- R-7. **The protected keys** of the ticket's `ticket.md`, compared raw against S per key, absent equal to absent: `queue`, `assignee`, `worker`, `worker_since`, `closed_at`, `closed_by`, `id`, `slug` and every `reserved_fields` entry. `priority` is protected only when the workflow reserves it, as the RFC's example does. Cost if wrong: a workflow that wants `priority` fixed must reserve it.
- R-8. **An allowed status** is S's, or one in the agent's `may_set` for which `is_reserved_status` is false. `may_set` is used as given, and the caller passes the definition of a valid `AgentEntry` (F-2). Cost if wrong: none for safety, since a reserved status in an unchecked `may_set` is still refused.
- R-9. **The approval check walks every commit reachable from T**, without hiding P, so a revocation reached through another branch is still seen. Cost if wrong: on a long history the walk reads one path per commit, which is milliseconds per thousand commits.
- R-10. **A known ID** is in the caller's set, a local or published `manyhands/ticket/<ID>` or `manyhands/document/<ID>` branch, or a folder at P. Cost if wrong: a document whose ID only an index knows needs the caller's set.
- R-11. **The desktop calls the library's rule**, keeping its behaviour. Cost if wrong: one more file touched in this Cycle.
- R-12. **The PRD's version** follows Cycle 04's outcome: if Cycle 04 landed a version bump and changelog entry for its notes, this Cycle's notes join that version's entry; if not, Task 7 adds the notes as Cycle 04 did and the owner is told at review-ready, as Cycle 04's ledger did. Cost if wrong: one more PRD edit.
- R-13. **K-5's E** replaces the RFC's literal rule 3, which an "ours" merge passes (settled from the RFC's attack list). Cost if wrong: a merge that drops a primary change outside `.manyhands/` is the agent's change, but is allowed there anyway (rule 5), so only changes under `.manyhands/` and to `.gitattributes` and `.gitmodules` are refused for it.
- R-14. **Merge base of T and P for step 4, and of A and B for X**, both required unique (R-2). Cost if wrong: as R-2.
- R-15. **Step 3 follows every parent** that carries the close status, so every setter must qualify. Cost if wrong: a merge of two lines that each set the close status needs both to have come from an approved run.

## Known Limits

The Cycle document's Known Limits.

## Unverified

- That `find_tree` reads a tree written by `Odb::write` with a `.git` entry (F-13); Task 1's `paths` rows and Task 3's rule 6 rows show it.
- That `merge_file_from_index` with default options neither reads attributes nor writes objects (F-10); Task 6's `merge=union` row and an object count before and after show it.
- That a revwalk over new commits fails with `NotFound` when a parent object is missing, before the commit-graph matters (F-11); Task 2's missing-parent row shows it.
- `icu_normalizer`'s API names at 2.3.0 (F-14); Task 1 compiles against them.

## Design Checkpoint Obligations

None. The security-focused review (plan Task 7) is the extra gate: its findings go through the fix loop before the final review.

## Alternatives Rejected

- **The net effect only**: decision 1.
- **libgit2's tree merge with attributes shut out**: decision 2.
- **The first-seen order for "later"**: decision 3.
- **The RFC's literal rule 3**: R-13.
- **libgit2's single merge base**: R-2.
- **Hiding P in the approval walk**: R-9.
- **The first-seen order as an input**: only membership is needed (decision 3).
- **A refusal per rule collected into a list**: the first is enough to flag the ticket, and a fixed order makes the answer stable.
- **`unicode-normalization`**: a new crate, where `icu_normalizer` is already built.

## Risks

- **The guard is the boundary.** A fault publishes or merges unapproved work. Every rule and every attack is a table row shown red first, and plan Task 7's reviewer is briefed to construct a run that passes but should not, and an approval that holds but should not.
- **Libgit2 behaviour read from source, not run** (Unverified). Each is pinned by a test before the code relies on it.
- **Cycle 04 changes before it lands.** Task 0 re-checks F-1 to F-3 and F-16 after its merge.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | `git2` cannot stop merge drivers | decision | Cycle decision 2; Part D | F-9, F-10 |
| Planning research | Commit-graph trusted without reading commits | ruling | R-1 | F-11 |
| Planning research | Several merge bases | ruling | R-2, R-14 | F-7, F-12 |
| Planning research | The tree builder refuses `.git` names | ruling | The fixture writes raw trees | F-13 |
| Planning research | An "ours" merge passes the RFC's rule 3 | settled | R-13 | RFC rule 3, "Testing" |
| Planning research | The RFC's example blocks are read by tests | ruling | D-1 leaves them | F-16 |
