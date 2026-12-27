//! What every binding of an authoring write owes the boundary, one table
//! over the bound commands: the replay of a finished request, the refusal
//! of a changed one, an interruption retried to completion, a failure
//! after the checkpoint reported as partial, and nothing left behind
//! after a rejection.

use manyhands::{
    canonical::metadata::{MetadataChange, MetadataPatch},
    repository::{
        DocumentCreateInput, DocumentDraft, DocumentSaveInput, FailurePoint, Mutation,
        RelationshipWrite, RequestState, TicketCreateInput, TicketFieldsWrite, TicketSaveInput,
        TicketSlugAssignInput,
    },
    results::{CheckpointEffect, DiscoveryEffect, Effects, Outcome, ResultCode, WriteEffect},
};

use crate::support::{
    FailOnce,
    conformance::{Ask, Row, Subject},
    items::{self, TICKET_A},
    mutation::{
        self, BODY, DOCUMENT, DOCUMENT_MOVED_PATH, DOCUMENT_NEW, DOCUMENT_NEW_PATH, DOCUMENT_PATH,
        REQUEST_1, REQUEST_2, TICKET_NEW, TITLE, World, recovery_actions,
    },
};

/// What a caller read before it made its request, and sends with every
/// call of it.
struct Tokens {
    /// The token of the request's item, for a request that has one.
    item: String,
    /// The absent token of `DOCUMENT_MOVED_PATH` in the document's context.
    absent: String,
}

/// Which request of a case to make.
#[derive(Clone, Copy)]
enum Input {
    /// The request.
    Same,
    /// The same request with another input: a mismatch under its ID.
    Changed,
    /// A request that is rejected with nothing written.
    Rejected,
}

struct Case {
    command: &'static str,
    /// The item the request writes.
    id: &'static str,
    /// Whether the fixture holds the item before the request.
    exists: bool,
    /// A request made before the case's own, for a command that writes
    /// content its caller did not send: a move writes the document's
    /// title and body where it takes it, and a short code assignment
    /// writes the ticket's fields back. The fixture's own items hold no
    /// sentinel, so without this the privacy scans of those two cases
    /// could not fail. It saves the sentinel title and body, which the
    /// case's request then reads from the file and carries.
    seed: Option<fn(&World) -> Mutation>,
    request: fn(&World, &Tokens, Input) -> Mutation,
    /// The code `Input::Rejected` is rejected with.
    rejection: ResultCode,
}

const OTHER_BODY: &str = "Another body.\n";

fn other_draft() -> DocumentDraft {
    DocumentDraft {
        title: TITLE.to_owned(),
        body: OTHER_BODY.to_owned(),
    }
}

const CASES: [Case; 6] = [
    Case {
        command: "document create",
        id: DOCUMENT_NEW,
        exists: false,
        seed: None,
        request: |world, _, input| {
            let create = |path: &str, draft| {
                Mutation::DocumentCreate(DocumentCreateInput {
                    root: world.root.clone(),
                    id: items::item_id(DOCUMENT_NEW),
                    path: path.into(),
                    draft,
                    metadata: Default::default(),
                })
            };
            match input {
                Input::Same => create(DOCUMENT_NEW_PATH, World::document_draft()),
                Input::Changed => create(DOCUMENT_NEW_PATH, other_draft()),
                // A document is at the path.
                Input::Rejected => create(DOCUMENT_PATH, World::document_draft()),
            }
        },
        rejection: ResultCode::OccupiedPath,
    },
    Case {
        command: "document save",
        id: DOCUMENT,
        exists: true,
        seed: None,
        request: |world, tokens, input| match input {
            Input::Same => world.document_save(DOCUMENT, &tokens.item),
            Input::Changed => Mutation::DocumentSave(DocumentSaveInput {
                draft: other_draft(),
                ..world.document_save_input(DOCUMENT, &tokens.item)
            }),
            Input::Rejected => world.document_save(DOCUMENT, "v1:stale"),
        },
        rejection: ResultCode::ExternalChange,
    },
    Case {
        command: "document move",
        id: DOCUMENT,
        exists: true,
        seed: Some(|world| world.document_save(DOCUMENT, &world.token(DOCUMENT))),
        request: |world, tokens, input| match input {
            Input::Same => {
                world.document_move(DOCUMENT, &tokens.item, DOCUMENT_MOVED_PATH, &tokens.absent)
            }
            Input::Changed => world.document_move(
                DOCUMENT,
                &tokens.item,
                "docs/moved/elsewhere.md",
                &tokens.absent,
            ),
            Input::Rejected => {
                world.document_move(DOCUMENT, "v1:stale", DOCUMENT_MOVED_PATH, &tokens.absent)
            }
        },
        rejection: ResultCode::ExternalChange,
    },
    Case {
        command: "ticket slug-assign",
        id: TICKET_A,
        exists: true,
        seed: Some(|world| world.save(TICKET_A, &world.token(TICKET_A))),
        request: |world, tokens, input| match input {
            Input::Same => world.slug_assign(TICKET_A, &tokens.item),
            Input::Changed => Mutation::TicketSlugAssign(TicketSlugAssignInput {
                initials: Some("zz".to_owned()),
                ..world.slug_assign_input(TICKET_A, &tokens.item)
            }),
            Input::Rejected => world.slug_assign(TICKET_A, "v1:stale"),
        },
        rejection: ResultCode::ExternalChange,
    },
    Case {
        command: "ticket create",
        id: TICKET_NEW,
        exists: false,
        seed: None,
        request: |world, _, input| match input {
            Input::Same => world.create(TICKET_NEW),
            Input::Changed => Mutation::TicketCreate(TicketCreateInput {
                draft: World::draft(TITLE, OTHER_BODY),
                ..world.create_input(TICKET_NEW)
            }),
            // A ticket that depends on itself.
            Input::Rejected => Mutation::TicketCreate(TicketCreateInput {
                deps: vec![TICKET_NEW.to_owned()],
                ..world.create_input(TICKET_NEW)
            }),
        },
        rejection: ResultCode::RelationshipCycle,
    },
    Case {
        command: "ticket save",
        id: TICKET_A,
        exists: true,
        seed: None,
        request: |world, tokens, input| match input {
            Input::Same => world.save(TICKET_A, &tokens.item),
            Input::Changed => Mutation::TicketSave(TicketSaveInput {
                draft: World::draft(TITLE, OTHER_BODY),
                ..world.save_input(TICKET_A, &tokens.item)
            }),
            Input::Rejected => world.save(TICKET_A, "v1:stale"),
        },
        rejection: ResultCode::ExternalChange,
    },
];

/// One run of a case: from the fixture as it is, where the item has no
/// editing context, or after the case's seed.
struct Run {
    case: &'static Case,
    seeded: bool,
}

impl std::ops::Deref for Run {
    type Target = Case;

    fn deref(&self) -> &Case {
        self.case
    }
}

/// Every case from the fixture as it is, and each case that has a seed
/// once more after it. The first set drives every command from an item
/// with no editing context; the second is what gives the privacy scans
/// of a move and a short code assignment content to find.
fn runs() -> Vec<Run> {
    let unseeded = CASES.iter().map(|case| Run {
        case,
        seeded: false,
    });
    let seeded = CASES
        .iter()
        .filter(|case| case.seed.is_some())
        .map(|case| Run { case, seeded: true });
    unseeded.chain(seeded).collect()
}

impl Run {
    /// The command, and whether this run is the seeded one.
    fn label(&self) -> String {
        format!(
            "{}{}",
            self.command,
            if self.seeded { ", seeded" } else { "" }
        )
    }

    /// The item's file in its editing context, if it has one, and the
    /// file at a move's destination there.
    fn context_files(&self, world: &World) -> [Option<String>; 2] {
        let path = match self.id {
            DOCUMENT => DOCUMENT_PATH.to_owned(),
            id => items::ticket_path(id),
        };
        [
            world.context_source(self.id, &path),
            world.context_source(self.id, DOCUMENT_MOVED_PATH),
        ]
    }

    fn tokens(&self, world: &World) -> Tokens {
        Tokens {
            item: if self.exists {
                world.token(self.id)
            } else {
                String::new()
            },
            absent: world.observe(DOCUMENT, DOCUMENT_MOVED_PATH),
        }
    }

    /// How many commits the item's branch has before the case's request.
    fn commits(&self) -> usize {
        usize::from(self.seeded)
    }

    /// A world for the case, seeded, with what its caller read from it.
    fn world(&self) -> (World, Tokens) {
        let world = World::new();
        if let (true, Some(seed)) = (self.seeded, self.seed) {
            let seeded = world.execute(REQUEST_2, seed(&world));
            assert_eq!(seeded.code, ResultCode::Ok, "{}: the seed", self.command);
            // What the request will carry holds the sentinels.
            let source = match self.id {
                DOCUMENT => world.context_source(DOCUMENT, DOCUMENT_PATH).unwrap(),
                id => world.worktree_source(id),
            };
            assert!(source.contains(TITLE) && source.contains(BODY), "{source}");
        }
        let tokens = self.tokens(&world);
        (world, tokens)
    }

    /// The same, with a service that fails once at `point`.
    fn failing_at(&self, point: FailurePoint) -> (World, Tokens) {
        let (mut world, tokens) = self.world();
        world.service = FailOnce::at(point).open_service(world.data.path());
        (world, tokens)
    }

    /// Asserts that `envelope` is the request's result, with the one
    /// commit on the item's branch, and that its record is finished.
    fn assert_finished(
        &self,
        world: &World,
        envelope: &manyhands::results::Envelope<manyhands::repository::MutationDataDto>,
        what: &str,
    ) {
        let what = format!("{}: {what}", self.label());
        assert_eq!(
            (envelope.outcome, envelope.code),
            (Outcome::Success, ResultCode::Ok),
            "{what}"
        );
        assert_eq!(envelope.command, self.command, "{what}");
        assert_eq!(envelope.effects.write, WriteEffect::Written, "{what}");
        assert_eq!(
            envelope.effects.checkpoint,
            CheckpointEffect::Committed,
            "{what}"
        );
        assert_eq!(
            envelope.effects.discovery,
            DiscoveryEffect::Current,
            "{what}"
        );
        assert_eq!(world.branch_commits(self.id), self.commits() + 1, "{what}");
        assert_eq!(
            envelope.effects.commit_oid,
            world.branch_tip(self.id).map(|tip| tip.to_string()),
            "{what}"
        );
        assert!(recovery_actions(envelope).is_empty(), "{what}");
        let record = world.record(REQUEST_1).expect("a record");
        assert_eq!(record.state, RequestState::Finished, "{what}");
        assert_eq!(record.command, self.command, "{what}");
        assert_eq!(
            record.result.map(|result| result.effects),
            Some(envelope.effects.clone()),
            "{what}"
        );
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
    }
}

#[test]
fn a_finished_request_is_replayed_and_a_changed_one_is_refused() {
    for case in &runs() {
        let command = case.label();
        let (world, tokens) = case.world();
        let first = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        case.assert_finished(&world, &first, "the first call");
        let tip = world.branch_tip(case.id);
        let record = world.record(REQUEST_1);

        // The same request again, with the tokens it had: by now they are
        // stale, and the stored result is returned all the same.
        let replay = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        assert_eq!(replay, first, "{command}");
        assert_eq!(world.branch_tip(case.id), tip, "{command}");
        assert_eq!(world.record(REQUEST_1), record, "{command}");

        // The same request ID with another input.
        let changed = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Changed));
        assert_eq!(
            (changed.outcome, changed.code),
            (Outcome::Error, ResultCode::RequestMismatch),
            "{command}"
        );
        assert_eq!(changed.effects, Effects::not_requested(), "{command}");
        assert_eq!(changed.operation_id, None, "{command}");
        assert!(recovery_actions(&changed).is_empty(), "{command}");
        assert_eq!(world.branch_tip(case.id), tip, "{command}");
        assert_eq!(world.record(REQUEST_1), record, "{command}");
        assert_eq!(world.request_rows(), 1 + case.commits() as i64, "{command}");
    }
}

/// The points before its checkpoint a write can be interrupted at, and
/// whether its file was written by then.
const INTERRUPTIONS: [(FailurePoint, bool); 3] = [
    (FailurePoint::BeforeItemWrite, false),
    (
        FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence,
        true,
    ),
    (FailurePoint::BeforeCheckpointCommit, true),
];

#[test]
fn an_interrupted_request_is_finished_by_its_retry() {
    for case in &runs() {
        for (point, written) in INTERRUPTIONS {
            let what = format!("{}, {point:?}", case.label());
            let (mut world, tokens) = case.failing_at(point);
            let first = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
            // Written and not committed is an effect, so the result is
            // partial. Before the write nothing was done: an error, with
            // the operation's row pending all the same.
            let (outcome, write, checkpoint) = if written {
                (
                    Outcome::Partial,
                    WriteEffect::Written,
                    CheckpointEffect::Pending,
                )
            } else {
                (
                    Outcome::Error,
                    WriteEffect::NotRequested,
                    CheckpointEffect::NotRequested,
                )
            };
            assert_eq!(first.outcome, outcome, "{what}");
            assert_eq!(first.effects.write, write, "{what}");
            assert_eq!(first.effects.checkpoint, checkpoint, "{what}");
            assert_eq!(first.effects.commit_oid, None, "{what}");
            assert_eq!(
                crate::support::mutation::recovery_before_own_abandon(&first),
                ["request.retry"],
                "{what}"
            );
            assert_eq!(world.branch_commits(case.id), case.commits(), "{what}");
            let record = world.record(REQUEST_1).expect("the record stays");
            assert_eq!(
                (record.state, record.attempt),
                (RequestState::Accepted, 1),
                "{what}"
            );

            // A changed reuse of the request ID is refused, and says
            // whether an effect was left.
            let changed = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Changed));
            assert_eq!(changed.code, ResultCode::RequestMismatch, "{what}");
            assert_eq!(changed.outcome, outcome, "{what}");
            assert_eq!(changed.effects.write, write, "{what}");
            assert_eq!(changed.effects.checkpoint, checkpoint, "{what}");
            assert_eq!(world.record(REQUEST_1), Some(record), "{what}");

            // A fresh service, as the next process would open, and the
            // same input, tokens included.
            world.reopen();
            let retry = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
            case.assert_finished(&world, &retry, &what);
            assert_eq!(retry.operation_id, first.operation_id, "{what}");
            assert_eq!(world.record(REQUEST_1).unwrap().attempt, 2, "{what}");
        }
    }
}

#[test]
fn a_failure_after_the_checkpoint_is_partial_and_its_retry_reports_the_commit() {
    for case in &runs() {
        let command = case.label();
        let (mut world, tokens) = case.failing_at(FailurePoint::BeforeIndexTransactionCommit);
        let first = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        assert_eq!(
            (first.outcome, first.code),
            (Outcome::Partial, ResultCode::DiscoveryPending),
            "{command}"
        );
        assert_eq!(first.effects.write, WriteEffect::Written, "{command}");
        assert_eq!(
            first.effects.checkpoint,
            CheckpointEffect::Committed,
            "{command}"
        );
        assert_eq!(
            first.effects.discovery,
            DiscoveryEffect::Pending,
            "{command}"
        );
        assert_eq!(
            world.branch_commits(case.id),
            case.commits() + 1,
            "{command}"
        );
        let commit = world.branch_tip(case.id).map(|tip| tip.to_string());
        assert_eq!(first.effects.commit_oid, commit, "{command}");
        assert_eq!(
            crate::support::mutation::recovery_before_own_abandon(&first),
            ["operation.resume"],
            "{command}"
        );
        assert_eq!(
            world.record(REQUEST_1).map(|record| record.state),
            Some(RequestState::Accepted),
            "{command}"
        );

        world.reopen();
        let retry = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        case.assert_finished(&world, &retry, "the retry");
        assert_eq!(retry.effects.commit_oid, commit, "{command}");
    }
}

#[test]
fn a_lost_result_is_answered_with_the_request_s_commit() {
    for case in &runs() {
        let command = case.label();
        let (mut world, tokens) = case.failing_at(FailurePoint::BeforeRequestSettlement);
        let lost = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        assert_eq!(
            (lost.outcome, lost.code),
            (Outcome::Error, ResultCode::InternalError),
            "{command}"
        );
        assert_eq!(
            world.branch_commits(case.id),
            case.commits() + 1,
            "{command}"
        );
        let commit = world.branch_tip(case.id).map(|tip| tip.to_string());

        world.reopen();
        let retry = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        case.assert_finished(&world, &retry, "the retry");
        assert_eq!(retry.effects.commit_oid, commit, "{command}");
    }
}

#[test]
fn a_rejected_request_leaves_nothing_and_its_id_can_be_used_again() {
    for case in &runs() {
        let command = case.label();
        let (world, tokens) = case.world();
        let primary = world.primary_head();
        let document = world.primary_source_at(DOCUMENT_PATH);
        let tip = world.branch_tip(case.id);
        let context = case.context_files(&world);

        let rejected = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Rejected));
        assert_eq!(rejected.code, case.rejection, "{command}");
        assert_eq!(rejected.effects, Effects::not_requested(), "{command}");
        assert_eq!(rejected.operation_id, None, "{command}");
        if case.seeded {
            // The item has a context: nothing was written in it.
            assert_eq!(case.context_files(&world), context, "{command}");
            assert_eq!(context[1], None, "{command}");
        } else {
            world.assert_nothing_exists(REQUEST_1, case.id);
        }
        assert!(world.record(REQUEST_1).is_none(), "{command}");
        assert_eq!(world.pending_journal_rows(), 0, "{command}");
        assert_eq!(world.request_rows(), case.commits() as i64, "{command}");
        assert_eq!(world.branch_tip(case.id), tip, "{command}");
        assert_eq!(world.primary_head(), primary, "{command}");
        assert_eq!(
            world.primary_source_at(DOCUMENT_PATH),
            document,
            "{command}"
        );
        assert!(!world.root.join(DOCUMENT_MOVED_PATH).exists(), "{command}");
        assert!(!world.root.join(DOCUMENT_NEW_PATH).exists(), "{command}");

        // The same request ID, with the input corrected, runs at once.
        let corrected = world.execute(REQUEST_1, (case.request)(&world, &tokens, Input::Same));
        case.assert_finished(&world, &corrected, "the corrected request");
    }
}

/// The table's cases as rows of the conformance table, each from the
/// fixture as it is. Every case saves the sentinel title or body, or
/// moves or marks an item the fixture wrote; the world's own scan, when
/// it is dropped, is what shows that no request store kept any of it.
fn conforming<const CASE: usize>(rule: &mut dyn FnMut(&Subject<'_>)) -> Result<(), String> {
    let run = Run {
        case: &CASES[CASE],
        seeded: false,
    };
    let (world, tokens) = run.world();
    mutation::drive_plain(
        &world.service,
        world.data.path(),
        &|ask| {
            let input = match ask {
                Ask::Same | Ask::Unconsented => Input::Same,
                Ask::Changed => Input::Changed,
                Ask::Refused => Input::Rejected,
            };
            (run.request)(&world, &tokens, input)
        },
        rule,
    );
    Ok(())
}

/// The rows of the six authoring writes, in the order of `CASES`.
pub(crate) const CONFORMANCE: [Row; 6] = [
    Row::new("document create", false, "occupied_path", conforming::<0>),
    Row::new("document save", false, "external_change", conforming::<1>),
    Row::new("document move", false, "external_change", conforming::<2>),
    Row::new(
        "ticket slug-assign",
        false,
        "external_change",
        conforming::<3>,
    ),
    Row::new(
        "ticket create",
        false,
        "relationship_cycle",
        conforming::<4>,
    ),
    Row::new("ticket save", false, "external_change", conforming::<5>),
];

/// The rows above are of the cases they name, and are refused with the
/// code the case is.
#[test]
fn the_rows_of_the_conformance_table_are_this_table_s_cases() {
    for (row, case) in CONFORMANCE.iter().zip(&CASES) {
        assert_eq!(row.command, case.command);
        assert_eq!(
            row.refused_with,
            case.rejection.as_str(),
            "{}",
            case.command
        );
    }
}

/// A patch that sets each of `entries` to a JSON value.
fn patch(entries: &[(&str, serde_json::Value)]) -> MetadataPatch {
    MetadataPatch {
        entries: entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), MetadataChange::Set(value.clone())))
            .collect(),
    }
}

/// A save of `TICKET_A` that carries `metadata`.
fn save_with(world: &World, token: &str, metadata: MetadataPatch) -> Mutation {
    Mutation::TicketSave(TicketSaveInput {
        metadata,
        ..world.save_input(TICKET_A, token)
    })
}

/// A create of `TICKET_NEW` that carries `metadata`.
fn create_with(world: &World, metadata: MetadataPatch) -> Mutation {
    Mutation::TicketCreate(TicketCreateInput {
        metadata,
        ..world.create_input(TICKET_NEW)
    })
}

fn wave_and_component() -> MetadataPatch {
    patch(&[
        ("wave", serde_json::json!(3)),
        ("component", serde_json::json!("parser")),
    ])
}

#[test]
fn a_finished_metadata_request_replays_its_stored_answer() {
    let world = World::new();
    let token = world.token(TICKET_A);

    for create in [true, false] {
        let (id, request_id) = if create {
            (TICKET_NEW, REQUEST_1)
        } else {
            (TICKET_A, REQUEST_2)
        };
        let request = |world: &World, token: &str| {
            if create {
                create_with(world, wave_and_component())
            } else {
                save_with(world, token, wave_and_component())
            }
        };
        let first = world.execute(request_id, request(&world, &token));
        assert_eq!(
            (first.outcome, first.code),
            (Outcome::Success, ResultCode::Ok),
            "{id}"
        );
        let source = world.worktree_source(id);
        assert!(
            source.contains("wave: 3\ncomponent: parser\n"),
            "{id}: {source}"
        );
        assert_eq!(world.branch_commits(id), 1, "{id}");
        let tip = world.branch_tip(id);
        let record = world.record(request_id);

        // The tokens are stale by now, and the stored answer is returned.
        let replay = world.execute(request_id, request(&world, &token));
        assert_eq!(replay, first, "{id}");
        assert_eq!(world.branch_tip(id), tip, "{id}");
        assert_eq!(world.branch_commits(id), 1, "{id}");
        assert_eq!(world.worktree_source(id), source, "{id}");
        assert_eq!(world.record(request_id), record, "{id}");
    }
}

#[test]
fn the_same_request_with_another_metadata_patch_is_a_mismatch() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let first = world.execute(
        REQUEST_1,
        save_with(&world, &token, patch(&[("wave", serde_json::json!(3))])),
    );
    assert_eq!(first.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);
    let source = world.worktree_source(TICKET_A);
    let record = world.record(REQUEST_1);

    let changed = world.execute(
        REQUEST_1,
        save_with(&world, &token, patch(&[("wave", serde_json::json!(4))])),
    );
    assert_eq!(
        (changed.outcome, changed.code),
        (Outcome::Error, ResultCode::RequestMismatch)
    );
    assert_eq!(changed.effects, Effects::not_requested());
    assert_eq!(changed.operation_id, None);
    // A patch against none is another request too.
    let none = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(none.code, ResultCode::RequestMismatch);
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.worktree_source(TICKET_A), source);
    assert_eq!(world.record(REQUEST_1), record);
}

#[test]
fn a_metadata_patch_that_changes_nothing_is_already_applied() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let patch = || patch(&[("wave", serde_json::json!(3))]);
    let first = world.execute(REQUEST_1, save_with(&world, &token, patch()));
    assert_eq!(first.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);
    let source = world.worktree_source(TICKET_A);

    // Another request, from the token of the file as it is now, with the
    // same draft and the same patch: nothing to write.
    let again = world.execute(
        REQUEST_2,
        save_with(&world, &world.token(TICKET_A), patch()),
    );
    assert_eq!(
        (again.outcome, again.code),
        (Outcome::Noop, ResultCode::AlreadyApplied)
    );
    assert_eq!(again.effects.write, WriteEffect::Unchanged);
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.worktree_source(TICKET_A), source);
}

#[test]
fn a_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let patch = || patch(&[("wave", serde_json::json!(3))]);
    let first = world.execute(REQUEST_1, save_with(&world, &token, patch()));
    assert_eq!(first.outcome, Outcome::Success);
    let tip = world.branch_tip(TICKET_A);

    // A different request with the token of the file before the first
    // one's write: the file is already as it intends, and committed.
    let stale = world.execute(REQUEST_2, save_with(&world, &token, patch()));
    assert_eq!(
        (stale.outcome, stale.code),
        (Outcome::Noop, ResultCode::AlreadyApplied)
    );
    assert_eq!(stale.effects.write, WriteEffect::Unchanged);
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 1);
}

#[test]
fn a_metadata_save_with_a_stale_token_after_another_writer_changed_the_key_is_an_external_change() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let patch = || patch(&[("wave", serde_json::json!(3))]);
    let first = world.execute(REQUEST_1, save_with(&world, &token, patch()));
    assert_eq!(first.outcome, Outcome::Success);
    // Another writer commits another value of the key.
    let source = world.worktree_source(TICKET_A);
    assert!(source.contains("wave: 3\n"), "{source}");
    let theirs = source.replace("wave: 3\n", "wave: 9\n");
    let tip = world.commit_in_context(TICKET_A, &items::ticket_path(TICKET_A), &theirs);

    let stale = world.execute(REQUEST_2, save_with(&world, &token, patch()));
    assert_eq!(
        (stale.outcome, stale.code),
        (Outcome::Blocked, ResultCode::ExternalChange)
    );
    assert_eq!(stale.effects, Effects::not_requested());
    assert_eq!(world.branch_tip(TICKET_A), Some(tip));
    assert_eq!(world.worktree_source(TICKET_A), theirs);
    assert!(world.record(REQUEST_2).is_none());
}

#[test]
fn a_refused_ticket_metadata_patch_writes_nothing() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let mut too_deep = serde_json::json!("leaf");
    for _ in 0..65 {
        too_deep = serde_json::Value::Array(vec![too_deep]);
    }
    let cases: [(&str, &str, Mutation); 3] = [
        (
            "an owned key",
            TICKET_A,
            save_with(&world, &token, patch(&[("title", serde_json::json!("x"))])),
        ),
        (
            "a remove in a create",
            TICKET_NEW,
            create_with(
                &world,
                MetadataPatch {
                    entries: vec![("wave".to_owned(), MetadataChange::Remove)],
                },
            ),
        ),
        (
            "a value 65 deep",
            TICKET_A,
            save_with(&world, &token, patch(&[("deep", too_deep)])),
        ),
    ];
    for (what, id, mutation) in cases {
        let refused = world.execute(REQUEST_1, mutation);
        assert_eq!(
            (refused.outcome, refused.code),
            (Outcome::Error, ResultCode::InvalidInput),
            "{what}"
        );
        assert_eq!(refused.effects, Effects::not_requested(), "{what}");
        assert_eq!(refused.operation_id, None, "{what}");
        world.assert_nothing_exists(REQUEST_1, id);
        assert_eq!(world.request_rows(), 0, "{what}");
    }
}

/// A queue, a priority 1 and an assignee, the three fields set.
fn queue_priority_and_assignee() -> TicketFieldsWrite {
    TicketFieldsWrite {
        queue: RelationshipWrite::Set("implementation".to_owned()),
        priority: RelationshipWrite::Set(1),
        assignee: RelationshipWrite::Set("Ada Lovelace <ada@example.com>".to_owned()),
    }
}

/// A save of `TICKET_A` that carries `fields`.
fn save_with_fields(world: &World, token: &str, fields: TicketFieldsWrite) -> Mutation {
    Mutation::TicketSave(TicketSaveInput {
        fields,
        ..world.save_input(TICKET_A, token)
    })
}

/// A create of `TICKET_NEW` that carries `fields`.
fn create_with_fields(world: &World, fields: TicketFieldsWrite) -> Mutation {
    Mutation::TicketCreate(TicketCreateInput {
        fields,
        ..world.create_input(TICKET_NEW)
    })
}

#[test]
fn a_finished_fields_request_replays_and_another_value_is_a_mismatch() {
    let world = World::new();
    let token = world.token(TICKET_A);

    for create in [true, false] {
        let (id, request_id) = if create {
            (TICKET_NEW, REQUEST_1)
        } else {
            (TICKET_A, REQUEST_2)
        };
        let request = |world: &World, token: &str, fields: TicketFieldsWrite| {
            if create {
                create_with_fields(world, fields)
            } else {
                save_with_fields(world, token, fields)
            }
        };
        let first = world.execute(
            request_id,
            request(&world, &token, queue_priority_and_assignee()),
        );
        assert_eq!(
            (first.outcome, first.code),
            (Outcome::Success, ResultCode::Ok),
            "{id}"
        );
        let source = world.worktree_source(id);
        for line in [
            "queue: implementation\n",
            "priority: 1\n",
            "assignee: Ada Lovelace <ada@example.com>\n",
        ] {
            assert!(source.contains(line), "{id}: {line}: {source}");
        }
        assert_eq!(world.branch_commits(id), 1, "{id}");
        let tip = world.branch_tip(id);
        let record = world.record(request_id);

        // The tokens are stale by now, and the stored answer is returned.
        let replay = world.execute(
            request_id,
            request(&world, &token, queue_priority_and_assignee()),
        );
        assert_eq!(replay, first, "{id}");
        assert_eq!(world.branch_tip(id), tip, "{id}");
        assert_eq!(world.branch_commits(id), 1, "{id}");
        assert_eq!(world.worktree_source(id), source, "{id}");
        assert_eq!(world.record(request_id), record, "{id}");

        // Another value, another field and none at all are other requests.
        let another_value = TicketFieldsWrite {
            priority: RelationshipWrite::Set(2),
            ..queue_priority_and_assignee()
        };
        let another_field = TicketFieldsWrite {
            assignee: RelationshipWrite::Unchanged,
            ..queue_priority_and_assignee()
        };
        for (what, fields) in [
            ("another value", another_value),
            ("another field", another_field),
            ("none", TicketFieldsWrite::default()),
        ] {
            let changed = world.execute(request_id, request(&world, &token, fields));
            assert_eq!(
                (changed.outcome, changed.code),
                (Outcome::Error, ResultCode::RequestMismatch),
                "{id}: {what}"
            );
            assert_eq!(changed.effects, Effects::not_requested(), "{id}: {what}");
            assert_eq!(changed.operation_id, None, "{id}: {what}");
            assert_eq!(world.branch_tip(id), tip, "{id}: {what}");
            assert_eq!(world.worktree_source(id), source, "{id}: {what}");
            assert_eq!(world.record(request_id), record, "{id}: {what}");
        }
    }
}

#[test]
fn the_binding_refuses_bad_fields_before_reading() {
    let world = World::new();
    let token = world.token(TICKET_A);
    let queue = |write| TicketFieldsWrite {
        queue: write,
        ..Default::default()
    };
    let priority = |write| TicketFieldsWrite {
        priority: write,
        ..Default::default()
    };
    let assignee = |write| TicketFieldsWrite {
        assignee: write,
        ..Default::default()
    };
    let bad: [(&str, TicketFieldsWrite); 8] = [
        (
            "an empty queue",
            queue(RelationshipWrite::Set(String::new())),
        ),
        (
            "a queue with a control character",
            queue(RelationshipWrite::Set("a\nb".to_owned())),
        ),
        (
            "a priority past the maximum",
            priority(RelationshipWrite::Set(i32::MAX as u32 + 1)),
        ),
        (
            "an assignee that is no identity",
            assignee(RelationshipWrite::Set("ada".to_owned())),
        ),
        (
            "an assignee with a control character",
            assignee(RelationshipWrite::Set(
                "Ada\u{7} <ada@example.com>".to_owned(),
            )),
        ),
        ("a cleared queue", queue(RelationshipWrite::Clear)),
        ("a cleared priority", priority(RelationshipWrite::Clear)),
        ("a cleared assignee", assignee(RelationshipWrite::Clear)),
    ];
    for (what, fields) in &bad {
        // A create refuses every one of them, a cleared field among them.
        let refused = world.execute(REQUEST_1, create_with_fields(&world, fields.clone()));
        assert_eq!(
            (refused.outcome, refused.code),
            (Outcome::Error, ResultCode::InvalidInput),
            "create: {what}"
        );
        assert_eq!(refused.effects, Effects::not_requested(), "{what}");
        assert_eq!(refused.operation_id, None, "{what}");
        world.assert_nothing_exists(REQUEST_1, TICKET_NEW);
        assert_eq!(world.request_rows(), 0, "{what}");
    }
    // A save refuses the bad values, and takes a clear.
    for (what, fields) in &bad[..5] {
        let refused = world.execute(REQUEST_1, save_with_fields(&world, &token, fields.clone()));
        assert_eq!(
            (refused.outcome, refused.code),
            (Outcome::Error, ResultCode::InvalidInput),
            "save: {what}"
        );
        assert_eq!(refused.effects, Effects::not_requested(), "{what}");
        assert_eq!(refused.operation_id, None, "{what}");
        world.assert_nothing_exists(REQUEST_1, TICKET_A);
        assert_eq!(world.request_rows(), 0, "{what}");
    }
    // The ticket has no `priority` line yet: set one, so that the clear
    // removes a line that was there.
    let set = world.execute(
        REQUEST_2,
        save_with_fields(&world, &token, priority(RelationshipWrite::Set(3))),
    );
    assert_eq!((set.outcome, set.code), (Outcome::Success, ResultCode::Ok));
    assert!(world.worktree_source(TICKET_A).contains("priority: 3\n"));
    let token = world.token(TICKET_A);
    let cleared = world.execute(
        REQUEST_1,
        save_with_fields(&world, &token, priority(RelationshipWrite::Clear)),
    );
    assert_eq!(
        (cleared.outcome, cleared.code),
        (Outcome::Success, ResultCode::Ok)
    );
    assert!(!world.worktree_source(TICKET_A).contains("priority:"));
}
