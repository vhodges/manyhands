use std::path::PathBuf;

use manyhands::{
    repository::{
        AuthoringKind, ConflictNextAction, ConflictNextDto, MutationDataDto, OperationAction,
        OperationDto, OperationFamily, OperationId, OperationListDto, OperationNextAction,
        OperationOwner, ProgressEvent, ProgressStage, RequestId,
        SynchronizationConflictMutationDto, SynchronizationConflictType,
    },
    results::{Effects, Envelope, Outcome, RecoveryActionKind, ResultCode, Scope},
};

use super::{
    Operations, RecoveryControl, ResumeOffer, SYNCHRONIZATION_UNAVAILABLE, StopOffer,
    abandon_offered, recovery_control, recovery_label, resume_offer, stage_words,
};
use crate::desktop::{
    model::{
        activity::lifecycle_lines::LifecyclePath,
        list_state::LABEL_EMPTY,
        publication::{SyncOffer, SyncOutcome},
    },
    services::{
        ReadFailure, ReadResult,
        requests::{DesktopRequest, DesktopRequestId, Intent, Lane, RequestState},
        worker::{NotSent, RecordState, WorkerEvent},
    },
};

fn request(id: u64) -> DesktopRequest {
    DesktopRequest {
        id: DesktopRequestId(id),
        request_id: RequestId::new(),
        intent: Intent::IndexRefresh {
            root: PathBuf::from("/fixture/a"),
        },
        confirmation: None,
        lane: Lane::User,
        attempt: 1,
        state: RequestState::Queued,
        registered_root: None,
    }
}

fn progress(request_id: RequestId, stage: ProgressStage) -> ProgressEvent {
    ProgressEvent {
        request_id: request_id.to_string(),
        operation_id: None,
        command: "index refresh".to_owned(),
        scope: Scope::default(),
        stage,
        effects: Effects::not_requested(),
    }
}

fn ids(operations: &Operations) -> Vec<u64> {
    operations
        .requests()
        .iter()
        .map(|request| request.id.0)
        .collect()
}

#[test]
fn requests_are_listed_newest_first() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    operations.apply(WorkerEvent::Queued(request(2)));
    assert_eq!(ids(&operations), [2, 1]);
    assert!(matches!(
        operations.request(DesktopRequestId(1)).unwrap().state,
        RequestState::Queued
    ));
}

#[test]
fn a_request_runs_is_accepted_and_finishes() {
    let mut operations = Operations::default();
    let queued = request(1);
    let request_id = queued.request_id;
    let id = queued.id;
    operations.apply(WorkerEvent::Queued(queued));
    operations.apply(WorkerEvent::Started(id));
    assert!(matches!(
        operations.request(id).unwrap().state,
        RequestState::Running {
            stage: None,
            accepted: false
        }
    ));

    operations.apply(WorkerEvent::Progress(
        id,
        progress(request_id, ProgressStage::Accepted),
    ));
    operations.apply(WorkerEvent::Progress(
        id,
        progress(request_id, ProgressStage::Indexing),
    ));
    assert!(matches!(
        operations.request(id).unwrap().state,
        RequestState::Running {
            stage: Some(ProgressStage::Indexing),
            accepted: true
        }
    ));

    let envelope = Envelope::failure("index refresh", Scope::default(), ResultCode::Busy, vec![]);
    let message = envelope.message.clone();
    let expected = envelope.outcome;
    operations.apply(WorkerEvent::Finished(id, Box::new(envelope)));
    let RequestState::Finished(outcome, code, _, recovery, shown) =
        &operations.request(id).unwrap().state
    else {
        panic!("finished");
    };
    assert_eq!(*outcome, expected);
    assert_eq!(*code, ResultCode::Busy);
    assert!(recovery.is_empty());
    assert_eq!(*shown, message);
}

/// R-14: a same-ID re-entry never reports `Accepted` (fact 10), so any
/// stage marks the request accepted, as the worker does.
#[test]
fn any_stage_after_acceptance_marks_the_request_accepted() {
    let mut operations = Operations::default();
    let queued = request(1);
    let request_id = queued.request_id;
    let id = queued.id;
    operations.apply(WorkerEvent::Queued(queued));
    operations.apply(WorkerEvent::Started(id));
    operations.apply(WorkerEvent::Progress(
        id,
        progress(request_id, ProgressStage::Fetching),
    ));
    assert!(matches!(
        operations.request(id).unwrap().state,
        RequestState::Running {
            stage: Some(ProgressStage::Fetching),
            accepted: true
        }
    ));
}

#[test]
fn a_retry_keeps_the_request_and_its_place() {
    let mut operations = Operations::default();
    let first = request(1);
    let request_id = first.request_id;
    operations.apply(WorkerEvent::Queued(first));
    operations.apply(WorkerEvent::Queued(request(2)));
    operations.apply(WorkerEvent::Started(DesktopRequestId(1)));
    let envelope = Envelope::failure("index refresh", Scope::default(), ResultCode::Busy, vec![]);
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(envelope),
    ));

    let mut retried = request(1);
    retried.request_id = request_id;
    operations.apply(WorkerEvent::Queued(retried));
    assert_eq!(ids(&operations), [2, 1]);
    let request = operations.request(DesktopRequestId(1)).unwrap();
    assert_eq!(request.request_id, request_id);
    assert!(matches!(request.state, RequestState::Queued));
}

#[test]
fn removed_and_unsent_requests_say_so() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    operations.apply(WorkerEvent::Queued(request(2)));
    operations.apply(WorkerEvent::Removed(DesktopRequestId(1)));
    operations.apply(WorkerEvent::NotSent(
        DesktopRequestId(2),
        NotSent::SecretRequired,
    ));
    assert!(matches!(
        operations.request(DesktopRequestId(1)).unwrap().state,
        RequestState::Removed
    ));
    assert!(matches!(
        operations.request(DesktopRequestId(2)).unwrap().state,
        RequestState::NotSent(NotSent::SecretRequired)
    ));
}

#[test]
fn an_event_for_an_unknown_request_changes_nothing() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Started(DesktopRequestId(7)));
    assert!(operations.requests().is_empty());
}

#[test]
fn a_finished_request_can_be_dismissed() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    let envelope = Envelope::failure("index refresh", Scope::default(), ResultCode::Busy, vec![]);
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(envelope),
    ));
    operations.dismiss(DesktopRequestId(1));
    assert!(matches!(
        operations.request(DesktopRequestId(1)).unwrap().state,
        RequestState::Dismissed
    ));

    // A running request is not dismissed.
    operations.apply(WorkerEvent::Queued(request(2)));
    operations.apply(WorkerEvent::Started(DesktopRequestId(2)));
    operations.dismiss(DesktopRequestId(2));
    assert!(matches!(
        operations.request(DesktopRequestId(2)).unwrap().state,
        RequestState::Running { .. }
    ));
}

#[test]
fn a_removed_request_is_not_a_dismissed_one_and_can_be_dismissed() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    operations.apply(WorkerEvent::Removed(DesktopRequestId(1)));
    assert!(matches!(
        operations.request(DesktopRequestId(1)).unwrap().state,
        RequestState::Removed
    ));
    operations.dismiss(DesktopRequestId(1));
    assert!(matches!(
        operations.request(DesktopRequestId(1)).unwrap().state,
        RequestState::Dismissed
    ));
}

/// A finished request says its repository may have changed, once; a
/// request that never ran says nothing. A refresh can change items, so
/// it names the repository's items changed too.
#[test]
fn a_finished_request_marks_its_repository_changed() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    operations.apply(WorkerEvent::Queued(request(2)));
    operations.apply(WorkerEvent::Removed(DesktopRequestId(2)));
    assert!(operations.take_changed().is_empty());
    let envelope = Envelope::failure("index refresh", Scope::default(), ResultCode::Busy, vec![]);
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(envelope),
    ));
    let changed = operations.take_changed();
    assert_eq!(
        changed.roots.into_iter().collect::<Vec<_>>(),
        ["/fixture/a".to_owned()]
    );
    assert_eq!(
        changed.items.into_iter().collect::<Vec<_>>(),
        ["/fixture/a".to_owned()]
    );
    assert!(operations.take_changed().is_empty());
    operations.mark_changed("/fixture/b".to_owned(), false);
    let changed = operations.take_changed();
    assert_eq!(
        changed.roots.into_iter().collect::<Vec<_>>(),
        ["/fixture/b".to_owned()]
    );
    assert!(changed.items.is_empty());
}

/// Ruling R-B2: a finished request whose intent cannot change items
/// marks its repository changed, for its lists and pending operations,
/// but not its items, so no open tab reads again.
#[test]
fn a_finished_settings_request_does_not_mark_items_changed() {
    let mut operations = Operations::default();
    let mut remote = request(1);
    remote.intent = Intent::RemoteAdd {
        root: PathBuf::from("/fixture/a"),
        name: "origin".to_owned(),
        url: "ssh://git.example.invalid/a.git".to_owned(),
    };
    operations.apply(WorkerEvent::Queued(remote));
    let envelope = Envelope::failure("remote add", Scope::default(), ResultCode::Busy, vec![]);
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(envelope),
    ));
    let changed = operations.take_changed();
    assert_eq!(
        changed.roots.into_iter().collect::<Vec<_>>(),
        ["/fixture/a".to_owned()]
    );
    assert!(changed.items.is_empty());
}

/// R-27: a New folder that made its folder, and a Move that put its
/// document in place (or found it there), name that place, so the Documents
/// tree opens the folders above it. A refused request, and any other
/// intent, name nothing.
#[test]
fn a_folder_made_or_a_document_moved_names_its_place_to_reveal() {
    let intents = || {
        [
            Intent::FolderCreate {
                root: PathBuf::from("/fixture/a"),
                path: "docs/guides/new".to_owned(),
            },
            Intent::DocumentMove {
                root: PathBuf::from("/fixture/b"),
                id: "01ARZ3NDEKTSV4RRFFQ69G5FD0".parse().unwrap(),
                observation: None,
                destination_path: PathBuf::from("docs/plans/moved.md"),
                destination_observation: "absent".to_owned(),
            },
            Intent::IndexRefresh {
                root: PathBuf::from("/fixture/c"),
            },
        ]
    };
    let table = [
        (
            "made",
            ResultCode::Ok,
            Some(Outcome::Success),
            vec![
                ("/fixture/a", "docs/guides/new"),
                ("/fixture/b", "docs/plans/moved.md"),
            ],
        ),
        (
            "made with its index refresh owed",
            ResultCode::DiscoveryPending,
            Some(Outcome::Partial),
            vec![
                ("/fixture/a", "docs/guides/new"),
                ("/fixture/b", "docs/plans/moved.md"),
            ],
        ),
        (
            "found already done",
            ResultCode::AlreadyApplied,
            Some(Outcome::Noop),
            vec![
                ("/fixture/a", "docs/guides/new"),
                ("/fixture/b", "docs/plans/moved.md"),
            ],
        ),
        ("refused", ResultCode::Busy, None, Vec::new()),
    ];
    for (name, code, outcome, want) in table {
        let mut operations = Operations::default();
        for (n, intent) in intents().into_iter().enumerate() {
            let mut queued = request(n as u64 + 1);
            queued.intent = intent;
            operations.apply(WorkerEvent::Queued(queued));
            let envelope = match outcome {
                Some(outcome) => Envelope::mutation("request", Scope::default(), outcome, code),
                None => Envelope::failure("request", Scope::default(), code, vec![]),
            };
            operations.apply(WorkerEvent::Finished(
                DesktopRequestId(n as u64 + 1),
                Box::new(envelope),
            ));
        }
        let want: Vec<(String, String)> = want
            .into_iter()
            .map(|(root, path)| (root.to_owned(), path.to_owned()))
            .collect();
        assert_eq!(operations.take_changed().reveal, want, "{name}");
    }
}

/// A removal that succeeded names its root removed, so the workspace
/// closes its tabs and lets its selection go, and so does one that found
/// the registration already gone (ruling R-T13a). A refused one does not.
#[test]
fn a_successful_or_already_applied_removal_names_its_root_removed() {
    let mut operations = Operations::default();
    let removal = |id: u64, root: &str| {
        let mut removal = request(id);
        removal.intent = Intent::RepoRemove {
            root: PathBuf::from(root),
        };
        removal
    };
    operations.apply(WorkerEvent::Queued(removal(1, "/fixture/a")));
    operations.apply(WorkerEvent::Queued(removal(2, "/fixture/b")));
    operations.apply(WorkerEvent::Queued(removal(3, "/fixture/c")));
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(Envelope::mutation(
            "repo remove",
            Scope::default(),
            Outcome::Success,
            ResultCode::Ok,
        )),
    ));
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(2),
        Box::new(Envelope::failure(
            "repo remove",
            Scope::default(),
            ResultCode::NotRepository,
            vec![],
        )),
    ));
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(3),
        Box::new(Envelope::mutation(
            "repo remove",
            Scope::default(),
            Outcome::Noop,
            ResultCode::AlreadyApplied,
        )),
    ));
    let changed = operations.take_changed();
    assert_eq!(
        changed.removed.into_iter().collect::<Vec<_>>(),
        ["/fixture/a".to_owned(), "/fixture/c".to_owned()]
    );
    assert_eq!(changed.roots.len(), 3);
    assert!(changed.items.is_empty());
}

/// A refresh that succeeded names nothing removed.
#[test]
fn a_successful_refresh_names_nothing_removed() {
    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(Envelope::mutation(
            "index refresh",
            Scope::default(),
            Outcome::Success,
            ResultCode::Ok,
        )),
    ));
    assert!(operations.take_changed().removed.is_empty());
}

fn operation(
    family: OperationFamily,
    action: OperationAction,
    next: Option<OperationNextAction>,
) -> OperationDto {
    OperationDto {
        owes_only_index_hand_off: false,
        operation_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FAV".to_owned()),
        family,
        owner: OperationOwner::Repository,
        action,
        state: "pending".to_owned(),
        completed_step: None,
        next_action: next,
        item_id: None,
        key_id: None,
        worktree: None,
        updated_at: None,
        failure_code: None,
        failure_detail: None,
        attribution: Default::default(),
    }
}

fn list(items: Vec<OperationDto>) -> OperationListDto {
    OperationListDto {
        items,
        complete: true,
    }
}

/// Each repository's pending operations load under their own stamp; a
/// reload's earlier read is dropped, and a repository that is no longer
/// listed is let go.
#[test]
fn pending_operations_load_per_repository_and_drop_stale_reads() {
    let mut operations = Operations::default();
    let first = operations.load_pending("/fixture/a".to_owned());
    let second = operations.load_pending("/fixture/a".to_owned());
    let other = operations.load_pending("/fixture/b".to_owned());
    let row = operation(
        OperationFamily::Local,
        OperationAction::SaveTicket,
        Some(OperationNextAction::Resume),
    );
    assert!(!operations.apply_pending(first, ReadResult::Ok(list(vec![row.clone()]))));
    assert!(operations.apply_pending(second, ReadResult::Ok(list(vec![row]))));
    assert!(operations.apply_pending(other, ReadResult::Ok(list(vec![]))));
    assert_eq!(
        operations.pending()["/fixture/a"]
            .rows()
            .unwrap()
            .items
            .len(),
        1
    );
    assert_eq!(operations.pending()["/fixture/b"].label(), LABEL_EMPTY);

    // A repository that cannot be found is not resolved, and lists nothing.
    let gone = operations.load_pending("/fixture/b".to_owned());
    assert!(operations.apply_pending(
        gone,
        ReadResult::Failed(ReadFailure {
            code: ResultCode::InvalidPath,
            recovery: vec![],
        })
    ));
    assert!(!operations.pending().contains_key("/fixture/b"));

    operations.retain_pending(&[]);
    assert!(operations.pending().is_empty());
}

/// Resume is offered for a local operation waiting to be resumed, and
/// for a remote item or repository synchronization (E-10, decision 11);
/// a local-context synchronization waiting for it offers Resume too (D5
/// B6, E-5). No local recipe leaves a pending synchronization waiting to
/// be resumed, so the rows are built here; production code never builds
/// one.
#[test]
fn resume_is_offered_for_a_local_operation_and_a_synchronization() {
    let local = operation(
        OperationFamily::Local,
        OperationAction::SaveTicket,
        Some(OperationNextAction::Resume),
    );
    assert_eq!(resume_offer(&local), ResumeOffer::Offered);
    assert!(abandon_offered(&local));

    for action in [
        OperationAction::SynchronizeContext,
        OperationAction::SynchronizePrimary,
    ] {
        let remote = operation(
            OperationFamily::Remote,
            action,
            Some(OperationNextAction::Resume),
        );
        assert_eq!(resume_offer(&remote), ResumeOffer::Offered);
        assert!(!abandon_offered(&remote));

        // One that still holds the reservation, which no process works
        // under, is offered the abandon beside the resume; one a live
        // process holds is offered neither (the library lists it with no
        // next action). A stopped one, which holds nothing, offers none.
        let mut left = remote.clone();
        left.state = "reconciling".to_owned();
        left.attribution.live = Some(false);
        assert_eq!(resume_offer(&left), ResumeOffer::Offered);
        assert!(abandon_offered(&left));
        let mut working = left.clone();
        working.attribution.live = Some(true);
        working.next_action = None;
        assert_eq!(resume_offer(&working), ResumeOffer::NotOffered);
        assert!(!abandon_offered(&working));
        let mut stopped = left.clone();
        stopped.state = "interrupted".to_owned();
        assert!(!abandon_offered(&stopped));
    }

    let synchronization = operation(
        OperationFamily::Local,
        OperationAction::SynchronizeContext,
        Some(OperationNextAction::Resume),
    );
    assert_eq!(resume_offer(&synchronization), ResumeOffer::Offered);
    assert_eq!(
        SYNCHRONIZATION_UNAVAILABLE,
        "Synchronization is not available yet"
    );
    assert!(!abandon_offered(&synchronization));

    let waiting = operation(OperationFamily::Local, OperationAction::SaveTicket, None);
    assert_eq!(resume_offer(&waiting), ResumeOffer::NotOffered);
    let key = operation(
        OperationFamily::KeyMaterial,
        OperationAction::GenerateKey,
        Some(OperationNextAction::RetryGeneration),
    );
    assert_eq!(resume_offer(&key), ResumeOffer::NotOffered);
    assert!(!abandon_offered(&key));
}

/// What the library lists of a comment (`read/status.rs`): the
/// synchronization that publishes it with no next action, which offers
/// no Resume, and its `submit_comment` row while its local work waits,
/// which is a local operation and offers Resume. A remote synchronization
/// with no operation ID offers none either.
#[test]
fn a_comments_rows_offer_resume_only_for_its_local_work() {
    let mut publication = operation(
        OperationFamily::Remote,
        OperationAction::SynchronizeContext,
        None,
    );
    publication.item_id = Some("01ARZ3NDEKTSV4RRFFQ69G5FS0".to_owned());
    publication.state = "fetch_prepared".to_owned();
    assert_eq!(resume_offer(&publication), ResumeOffer::NotOffered);
    publication.state = "failed".to_owned();
    assert_eq!(resume_offer(&publication), ResumeOffer::NotOffered);

    let submitted = operation(
        OperationFamily::Local,
        OperationAction::SubmitComment,
        Some(OperationNextAction::Resume),
    );
    assert_eq!(resume_offer(&submitted), ResumeOffer::Offered);

    let mut unnamed = operation(
        OperationFamily::Remote,
        OperationAction::SynchronizePrimary,
        Some(OperationNextAction::Resume),
    );
    unnamed.operation_id = None;
    assert_eq!(resume_offer(&unnamed), ResumeOffer::NotOffered);
}

/// A synchronization of an item's context with no remote offers Resume
/// (D5 B6, E-5), and so does one of the primary branch with no remote;
/// neither is offered Abandon.
#[test]
fn resume_is_offered_for_a_local_context_sync() {
    for action in [
        OperationAction::SynchronizeContext,
        OperationAction::SynchronizePrimary,
    ] {
        let local = operation(
            OperationFamily::Local,
            action,
            Some(OperationNextAction::Resume),
        );
        assert_eq!(resume_offer(&local), ResumeOffer::Offered);
        assert!(!abandon_offered(&local));
    }
}

/// The resume of `operation_id` in `/fixture/a`, accepted and running,
/// with `rows` listed pending there.
fn running_resume(rows: Vec<OperationDto>, operation_id: &str) -> (Operations, DesktopRequestId) {
    let mut operations = Operations::default();
    let stamp = operations.load_pending("/fixture/a".to_owned());
    assert!(operations.apply_pending(stamp, ReadResult::Ok(list(rows))));
    let resume = DesktopRequest {
        intent: Intent::OperationResume {
            root: PathBuf::from("/fixture/a"),
            operation_id: OperationId::parse(operation_id).unwrap(),
        },
        ..request(1)
    };
    let (id, request_id) = (resume.id, resume.request_id);
    operations.apply(WorkerEvent::Queued(resume));
    operations.apply(WorkerEvent::Started(id));
    operations.apply(WorkerEvent::Progress(
        id,
        progress(request_id, ProgressStage::Fetching),
    ));
    (operations, id)
}

/// R-1, decision 11: a resume that takes up a remote item or repository
/// synchronization listed pending stops at its safe points, so once
/// accepted it offers Stop at a safe point, with a publication remote
/// (R-15).
#[test]
fn an_accepted_resume_offers_stop() {
    for action in [
        OperationAction::SynchronizeContext,
        OperationAction::SynchronizePrimary,
    ] {
        let row = operation(OperationFamily::Remote, action, None);
        let named = row.operation_id.clone().unwrap();
        let (operations, id) = running_resume(vec![row], &named);
        assert_eq!(operations.stop_offer(id, true), StopOffer::Offered);
        assert_eq!(operations.stop_offer(id, false), StopOffer::NotOffered);
    }
}

/// Stop pressed on a resume reads Stopping… until it ends, even when a
/// read of the pending operations since no longer lists the operation it
/// took up.
#[test]
fn a_stopping_resume_reads_stopping_after_its_row_goes() {
    let row = operation(
        OperationFamily::Remote,
        OperationAction::SynchronizePrimary,
        None,
    );
    let named = row.operation_id.clone().unwrap();
    let (mut operations, id) = running_resume(vec![row], &named);
    operations.stopping(id);
    assert_eq!(operations.stop_offer(id, true), StopOffer::Stopping);
    let stamp = operations.load_pending("/fixture/a".to_owned());
    assert!(operations.apply_pending(stamp, ReadResult::Ok(list(vec![]))));
    assert_eq!(operations.stop_offer(id, true), StopOffer::Stopping);
}

/// A resume of local work ignores its token after acceptance
/// (`bind/resume.rs`), so it reads Finishing, never Stop: a local
/// operation, a comment's `submit_comment` row, a local-context
/// synchronization, and an operation the pending read does not list.
#[test]
fn a_local_resume_reads_finishing_never_stop() {
    for (family, action) in [
        (OperationFamily::Local, OperationAction::SaveTicket),
        (OperationFamily::Local, OperationAction::SubmitComment),
        (OperationFamily::Local, OperationAction::SynchronizeContext),
    ] {
        let row = operation(family, action, Some(OperationNextAction::Resume));
        let named = row.operation_id.clone().unwrap();
        let (operations, id) = running_resume(vec![row], &named);
        assert_eq!(operations.stop_offer(id, true), StopOffer::NotOffered);
    }
    let row = operation(
        OperationFamily::Remote,
        OperationAction::SynchronizePrimary,
        None,
    );
    let (operations, id) = running_resume(vec![row], "01ARZ3NDEKTSV4RRFFQ69G5FAW");
    assert_eq!(operations.stop_offer(id, true), StopOffer::NotOffered);
}

/// Every recovery action maps to a control D1 offers; one that names
/// nothing this session can act on shows as text, unavailable.
#[test]
fn recovery_actions_map_to_controls() {
    use RecoveryActionKind as Kind;
    let expected = [
        (Kind::IndexRefresh, RecoveryControl::IndexRefresh),
        (Kind::IndexRebuild, RecoveryControl::IndexRebuild),
        (Kind::RequestRetry, RecoveryControl::Retry),
        (Kind::RequestPrepare, RecoveryControl::Prepare),
        (Kind::RequestCancel, RecoveryControl::Cancel),
        (Kind::OperationResume, RecoveryControl::Resume),
        (Kind::OperationAbandon, RecoveryControl::Abandon),
        (Kind::RepoIdentitySet, RecoveryControl::IdentitySet),
        (Kind::HostApprove, RecoveryControl::CheckHost),
        (Kind::HostReplace, RecoveryControl::CheckHost),
        (Kind::RepoInspect, RecoveryControl::Inspect),
        // No button: repair is `manyhands-cli remote history` for now.
        (Kind::RemoteHistory, RecoveryControl::Inspect),
        // The operation in the way is among the repository's details.
        (Kind::OperationShow, RecoveryControl::Inspect),
        // A conflict in the way is shown; giving it up is confirmed first.
        (Kind::ConflictShow, RecoveryControl::Inspect),
        (Kind::ConflictAbandon, RecoveryControl::GiveUp),
    ];
    assert_eq!(expected.len(), Kind::ALL.len());
    for (kind, control) in expected {
        assert_eq!(recovery_control(kind), control, "{}", kind.as_str());
        assert!(!recovery_label(kind).is_empty());
    }
}

/// `repo.inspect` opens the Repositories page for the root it names, or
/// for the request's own root when it names none. No local command D1
/// runs offers it (only an interrupted synchronization does), so this is
/// a model test over the envelope's recovery.
#[test]
fn the_inspect_recovery_names_the_root_to_check() {
    use super::RecoveryStep;
    use manyhands::results::RecoveryAction;

    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    let named = RecoveryAction::new(
        RecoveryActionKind::RepoInspect,
        [("root", "/fixture/elsewhere".into())],
    );
    let bare = RecoveryAction::new(RecoveryActionKind::RepoInspect, []);
    let id = DesktopRequestId(1);
    assert!(matches!(
        operations.recovery_step(id, &named),
        Some(RecoveryStep::Inspect(root)) if root == std::path::Path::new("/fixture/elsewhere")
    ));
    assert!(matches!(
        operations.recovery_step(id, &bare),
        Some(RecoveryStep::Inspect(root)) if root == std::path::Path::new("/fixture/a")
    ));
}

/// `repo.identity_set` opens the identity form for the root it names, or
/// for the request's own root when it names none.
#[test]
fn the_identity_recovery_names_the_root_to_set() {
    use super::RecoveryStep;
    use manyhands::results::RecoveryAction;

    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    let named = RecoveryAction::new(
        RecoveryActionKind::RepoIdentitySet,
        [("root", "/fixture/elsewhere".into())],
    );
    let bare = RecoveryAction::new(RecoveryActionKind::RepoIdentitySet, []);
    let id = DesktopRequestId(1);
    assert!(matches!(
        operations.recovery_step(id, &named),
        Some(RecoveryStep::IdentitySet(root)) if root == std::path::Path::new("/fixture/elsewhere")
    ));
    assert!(matches!(
        operations.recovery_step(id, &bare),
        Some(RecoveryStep::IdentitySet(root)) if root == std::path::Path::new("/fixture/a")
    ));
}

/// A prompt the worker sends is kept until the workspace takes it, and is
/// taken once. Its reply is untouched until then: the worker still waits.
#[test]
fn a_prompt_is_kept_until_taken_once() {
    use crate::desktop::services::prompts::{PromptReply, PromptRequest};
    use futures::channel::oneshot;
    use manyhands::repository::{SharedKeyId, keys::UnlockReason};

    let mut operations = Operations::default();
    assert!(operations.take_prompt().is_none());
    let (reply, mut answer) = oneshot::channel();
    operations.apply(WorkerEvent::Prompt(PromptRequest {
        key_id: SharedKeyId::new(),
        label: "primary".to_owned(),
        reason: UnlockReason::ProtectedKey,
        reply,
    }));
    assert!(operations.has_prompt());
    assert!(matches!(answer.try_recv(), Ok(None)));
    let prompt = operations.take_prompt().expect("the prompt is kept");
    assert_eq!(prompt.label, "primary");
    assert!(!operations.has_prompt());
    assert!(operations.take_prompt().is_none());
    prompt.answer(PromptReply::Cancelled);
    assert!(matches!(
        answer.try_recv(),
        Ok(Some(PromptReply::Cancelled))
    ));
    // No request was listed for it.
    assert!(operations.requests().is_empty());
}

/// Ruling R-T13a: our own removal answered `already_applied` counts as
/// removed, and so does marking a root removed.
#[test]
fn a_removal_already_applied_names_its_root_removed() {
    let mut operations = Operations::default();
    let mut removal = request(1);
    removal.intent = Intent::RepoRemove {
        root: PathBuf::from("/fixture/a"),
    };
    operations.apply(WorkerEvent::Queued(removal));
    operations.apply(WorkerEvent::Finished(
        DesktopRequestId(1),
        Box::new(Envelope::mutation(
            "repo remove",
            Scope::default(),
            Outcome::Noop,
            ResultCode::AlreadyApplied,
        )),
    ));
    assert_eq!(
        operations
            .take_changed()
            .removed
            .into_iter()
            .collect::<Vec<_>>(),
        ["/fixture/a".to_owned()]
    );
    operations.mark_removed("/fixture/b".to_owned());
    let changed = operations.take_changed();
    assert_eq!(
        changed.removed.into_iter().collect::<Vec<_>>(),
        ["/fixture/b".to_owned()]
    );
    assert_eq!(
        changed.roots.into_iter().collect::<Vec<_>>(),
        ["/fixture/b".to_owned()]
    );
}

/// `host.approve` and `host.replace` open the Hosts page and check the
/// host they name for the root they name: what the host presents decides
/// which of the two is offered there. An authority the page cannot read,
/// or none, offers nothing.
#[test]
fn the_host_recoveries_check_the_host_they_name() {
    use super::RecoveryStep;
    use manyhands::{repository::transport::SshAuthority, results::RecoveryAction};

    let mut operations = Operations::default();
    operations.apply(WorkerEvent::Queued(request(1)));
    let id = DesktopRequestId(1);
    let action = |kind, authority: &str| {
        RecoveryAction::new(
            kind,
            [
                ("authority", authority.into()),
                ("root", "/fixture/elsewhere".into()),
            ],
        )
    };
    for kind in [
        RecoveryActionKind::HostApprove,
        RecoveryActionKind::HostReplace,
    ] {
        assert!(matches!(
            operations.recovery_step(id, &action(kind, "git.example.com:2222")),
            Some(RecoveryStep::CheckHost { root, authority })
                if root == std::path::Path::new("/fixture/elsewhere")
                    && authority == SshAuthority { host: "git.example.com".to_owned(), port: 2222 }
        ));
        assert!(matches!(
            operations.recovery_step(id, &action(kind, "[2001:db8::1]:22")),
            Some(RecoveryStep::CheckHost { authority, .. })
                if authority == SshAuthority { host: "2001:db8::1".to_owned(), port: 22 }
        ));
        for unreadable in ["git.example.com", "git.example.com:port", ""] {
            assert!(
                operations
                    .recovery_step(id, &action(kind, unreadable))
                    .is_none(),
                "{unreadable}"
            );
        }
        // With no arguments it names no host.
        let bare = RecoveryAction::new(kind, []);
        assert!(operations.recovery_step(id, &bare).is_none());
    }
}

/// A host observation's answer is kept for the page that asked, by its
/// request: it is no request of the operation area, and changes nothing
/// a view reads again.
#[test]
fn a_host_observation_is_kept_for_the_page_that_asked() {
    let mut operations = Operations::default();
    let id = DesktopRequestId(7);
    assert!(operations.observation(id).is_none());
    operations.apply(WorkerEvent::Started(id));
    operations.apply(WorkerEvent::HostObserved(
        id,
        Envelope::failure(
            "host observe",
            Scope::default(),
            ResultCode::InternalError,
            Vec::new(),
        ),
    ));
    let observed = operations.observation(id).expect("kept");
    assert_eq!(observed.code, ResultCode::InternalError);
    assert!(operations.observation(DesktopRequestId(8)).is_none());
    assert!(operations.requests().is_empty());
    assert!(operations.take_changed().is_empty());
}

/// A promotion's or closure's parent row (L2) is listed as remote work
/// with Resume, but it is not a synchronization: `resume_offer` does not
/// offer it, nor show it unavailable as a local-context synchronization
/// is. Its own row offers Resume instead (D5 Part C,
/// `view/operations/resume.rs`). It is never offered Abandon. The rows are
/// built here as `read/status.rs` lists them.
#[test]
fn a_lifecycle_row_is_not_a_synchronization() {
    for action in [OperationAction::Promote, OperationAction::Close] {
        let mut row = operation(
            OperationFamily::Remote,
            action,
            Some(OperationNextAction::Resume),
        );
        row.item_id = Some("01ARZ3NDEKTSV4RRFFQ69G5FS0".to_owned());
        row.state = "integrating".to_owned();
        row.completed_step = Some("integrating".to_owned());
        assert_eq!(resume_offer(&row), ResumeOffer::NotOffered, "{action:?}");
        assert!(!abandon_offered(&row), "{action:?}");

        row.next_action = None;
        assert_eq!(resume_offer(&row), ResumeOffer::NotOffered, "{action:?}");
    }
}

/// B3, B4: what settles a conflict clears its review, the banner's and the
/// entries': a resolution applied, found already applied, or applied with
/// its hand-off owed (`discovery_pending`, a Resume on the row away from
/// done: nothing is left to choose); a resume that finds the repair made
/// outside already in place (`already_applied`) as one answered ok does.
/// Another operation's answer, or a resolution that did not apply, leaves it.
#[test]
fn what_settles_a_conflict_clears_its_review() {
    const SYNCHRONIZATION: &str = "01M4CC0VN1KTQFSVR99378TDHV";
    const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY9";
    let root = || PathBuf::from("/fixture/a");
    let operation = |text: &str| OperationId::parse(text).unwrap();
    let resolve = || Intent::ConflictResolve {
        root: root(),
        operation_id: operation(SYNCHRONIZATION),
        observation: String::new(),
        resolutions: Vec::new(),
    };
    let resume = |text: &str| Intent::OperationResume {
        root: root(),
        operation_id: operation(text),
    };
    let answer = |code| {
        Envelope::<MutationDataDto>::classified_mutation(
            "conflict resolve",
            Scope::default(),
            false,
            code,
            Effects::not_requested(),
            false,
        )
    };
    let conflicted = answer(ResultCode::RecoveryRequired).with_data(
        MutationDataDto::SynchronizationConflict(SynchronizationConflictMutationDto {
            r#type: SynchronizationConflictType::SynchronizationConflict,
            conflict: ConflictNextDto {
                operation_id: SYNCHRONIZATION.to_owned(),
                next_action: ConflictNextAction::Resolve,
            },
        }),
    );
    for (intent, code, settled) in [
        (resolve(), ResultCode::Ok, true),
        (resolve(), ResultCode::AlreadyApplied, true),
        (resolve(), ResultCode::DiscoveryPending, true),
        (resolve(), ResultCode::ExternalChange, false),
        (resume(SYNCHRONIZATION), ResultCode::Ok, true),
        (resume(SYNCHRONIZATION), ResultCode::AlreadyApplied, true),
        (resume(SYNCHRONIZATION), ResultCode::RecoveryRequired, false),
        (resume(OTHER), ResultCode::AlreadyApplied, false),
    ] {
        let mut operations = Operations::default();
        let share = DesktopRequest {
            intent: Intent::ItemSync {
                root: root(),
                kind: AuthoringKind::Ticket,
                id: "01M4CC0VN2K8DBHNMZ46NTX5JJ".parse().unwrap(),
            },
            ..request(1)
        };
        operations.apply(WorkerEvent::Queued(share));
        operations.apply(WorkerEvent::Started(DesktopRequestId(1)));
        operations.apply(WorkerEvent::Finished(
            DesktopRequestId(1),
            Box::new(conflicted.clone()),
        ));
        assert!(operations.review(DesktopRequestId(1)).is_some());
        let settling = DesktopRequest {
            intent: intent.clone(),
            ..request(2)
        };
        operations.apply(WorkerEvent::Queued(settling));
        operations.apply(WorkerEvent::Started(DesktopRequestId(2)));
        operations.apply(WorkerEvent::Finished(
            DesktopRequestId(2),
            Box::new(answer(code)),
        ));
        assert_eq!(
            operations.review(DesktopRequestId(1)).is_none(),
            settled,
            "{} answered {}",
            intent.label(),
            code.as_str()
        );
    }
}

/// K-27, Fact 26, E4: a pending retirement is offered Resume when the
/// in-flight record's entry names its operation, and, with no entry, only
/// when all it owes is its index hand-off; otherwise only Abandon is. An
/// automatic poll's row of the desktop's own is still not offered it.
#[test]
fn retirement_resume_needs_an_entry_or_only_a_hand_off() {
    use crate::desktop::{
        model::operations::resume_offer_among, test_support::retire::pending_row,
    };
    use std::collections::HashSet;

    let operation = OperationId::new();
    let id = operation.to_string();
    let none = HashSet::new();
    let entered = HashSet::from([operation]);
    let (own, other) = (HashSet::from([OperationId::new()]), HashSet::new());

    // The work is not recorded as done: an original request is needed.
    for (state, step) in [
        ("created", None),
        ("created", Some("worktree_observed")),
        (
            "context_worktree_released",
            Some("context_worktree_released"),
        ),
        // Recorded as done, but not handed off to indexing yet.
        ("created", Some("context_branch_released")),
    ] {
        let row = pending_row(&id, state, step);
        assert_eq!(
            resume_offer_among(&row, &own, &entered),
            ResumeOffer::Offered,
            "{state} {step:?}: with an entry"
        );
        assert_eq!(
            resume_offer_among(&row, &own, &none),
            ResumeOffer::NotOffered,
            "{state} {step:?}: with no entry"
        );
        assert!(abandon_offered(&row), "{state} {step:?}: Abandon stays");
    }

    // All the row owes is its hand-off: Resume needs no original.
    for step in [
        "context_branch_released",
        "context_retirement_absent",
        "context_retirement_preserved",
    ] {
        for state in [
            "authoritative_observed",
            "indexing",
            "index_invalidated",
            "failed",
            "retry",
        ] {
            let mut row = pending_row(&id, state, Some(step));
            row.owes_only_index_hand_off = true;
            for entries in [&none, &entered] {
                assert_eq!(
                    resume_offer_among(&row, &other, entries),
                    ResumeOffer::Offered,
                    "{state} {step}"
                );
            }
        }
    }

    // A row Resume does not take up stays unoffered with an entry too.
    let mut waiting = pending_row(&id, "created", None);
    waiting.next_action = None;
    assert_eq!(
        resume_offer_among(&waiting, &other, &entered),
        ResumeOffer::NotOffered
    );
}

/// A share is classified once, when it finishes, from the attempt the drain
/// noted before `apply` (F2, P9; R-8). A retry clears the result and the
/// note; a `Finished` the drain never noted reads as an unknown record that
/// was no Give up's, which offers no Give up.
#[test]
fn shares_are_classified_once() {
    use SyncOffer as O;
    /// One row: what the drain noted, whether the share is retried before
    /// it finishes again, and the attempt and offers the result reads.
    struct Row {
        name: &'static str,
        noted: Option<(RecordState, bool)>,
        retried: bool,
        record: RecordState,
        after_give_up: bool,
        offers: &'static [SyncOffer],
    }
    let rows = [
        Row {
            name: "noted accepted",
            noted: Some((RecordState::Accepted, false)),
            retried: false,
            record: RecordState::Accepted,
            after_give_up: false,
            offers: &[O::Unlock, O::GiveUp],
        },
        Row {
            name: "noted accepted after a give up",
            noted: Some((RecordState::Accepted, true)),
            retried: false,
            record: RecordState::Accepted,
            after_give_up: true,
            offers: &[O::Unlock],
        },
        Row {
            name: "a retry clears the result, and the note with it",
            noted: Some((RecordState::Finished, false)),
            retried: true,
            record: RecordState::Unknown,
            after_give_up: false,
            offers: &[O::Unlock],
        },
        Row {
            name: "fabricated, never noted",
            noted: None,
            retried: false,
            record: RecordState::Unknown,
            after_give_up: false,
            offers: &[O::Unlock],
        },
    ];
    for Row {
        name: row,
        noted,
        retried,
        record,
        after_give_up,
        offers,
    } in rows
    {
        let mut operations = Operations::default();
        let queued = DesktopRequest {
            intent: Intent::RepoSync {
                root: PathBuf::from("/fixture/a"),
            },
            ..request(1)
        };
        let id = queued.id;
        let finish = |operations: &mut Operations| {
            let envelope = Envelope::classified_mutation(
                "repo sync",
                Scope::default(),
                false,
                ResultCode::UnlockRequired,
                Effects::not_requested(),
                false,
            );
            operations.apply(WorkerEvent::Finished(id, Box::new(envelope)));
        };
        operations.apply(WorkerEvent::Queued(queued.clone()));
        operations.apply(WorkerEvent::Started(id));
        if retried {
            if let Some((record, gave_up)) = noted {
                operations.note_share_attempt(id, record, gave_up);
            }
            finish(&mut operations);
            assert!(operations.share_result(id).is_some(), "{row}");
            operations.apply(WorkerEvent::Queued(queued));
            assert!(operations.share_result(id).is_none(), "{row}");
            assert!(operations.share_results.is_empty(), "{row}");
            assert!(operations.share_attempts.is_empty(), "{row}");
            operations.apply(WorkerEvent::Started(id));
        } else if let Some((record, gave_up)) = noted {
            operations.note_share_attempt(id, record, gave_up);
        }
        finish(&mut operations);
        let result = operations
            .share_result(id)
            .expect("a finished share")
            .clone();
        assert_eq!(result.outcome, SyncOutcome::NeedsUnlock, "{row}");
        assert_eq!(result.attempt.record, record, "{row}");
        assert_eq!(result.attempt.after_give_up, after_give_up, "{row}");
        assert_eq!(result.offers(), offers, "{row}");
        // The test-only form classifies the same answer from the same
        // attempt, and under another record on purpose.
        assert_eq!(
            operations.classify_share(id, record, after_give_up),
            Some(result),
            "{row}"
        );
    }
}

/// What a running request says at each stage, whatever it is (F3, P10):
/// the share column of the stage words, `Writing` reading "Saving…", and
/// the primary branch named only where the stage is about it.
#[test]
fn stages_are_shown() {
    let rows: [(ProgressStage, &str); 14] = [
        (ProgressStage::Accepted, "Getting ready…"),
        (ProgressStage::Observing, "Getting ready…"),
        (ProgressStage::Writing, "Saving…"),
        (ProgressStage::Connecting, "Connecting…"),
        (ProgressStage::Fetching, "Bringing in changes…"),
        (ProgressStage::UpdatingLocal, "Merging changes…"),
        (ProgressStage::Pushing, "Sending your saved changes…"),
        (ProgressStage::Verifying, "Checking it arrived…"),
        (ProgressStage::Indexing, "Updating the list…"),
        (ProgressStage::Recording, "Marking it closed…"),
        (ProgressStage::Integrating, "Merging into {primary}…"),
        (ProgressStage::Publishing, "Sharing {primary}…"),
        (ProgressStage::CleaningUp, "Tidying up…"),
        (ProgressStage::Stopping, "Stopping at a safe point…"),
    ];
    assert_eq!(
        rows.map(|(stage, _)| stage),
        ProgressStage::ALL,
        "a row for every stage"
    );
    for (stage, words) in rows {
        for (primary, name) in [(None, "the primary branch"), (Some("trunk"), "trunk")] {
            assert_eq!(
                stage_words(stage, primary, LifecyclePath::Direct),
                words.replace("{primary}", name),
                "{stage:?} {primary:?}"
            );
        }
    }
}

/// LP1 (design Part K; Table K's S1, S2, S3 and S4 rows): every answer
/// whose data is `Lifecycle`, `PullRequestClosure`, `PullRequestPromotion`
/// or `ContextCleanup`, to any request (its own, an `OperationResume`, a
/// resend), and an `OperationResume` of a listed lifecycle row answered
/// with data of any other variant (decision 11, Ruling 6a-7), is kept as
/// a lifecycle answer, tells the lock, and has its item found: from the
/// data's `item_id`, else the answer's `scope.item_id`, else the lock row
/// of its operation, else the request's intent. A resume answered with no
/// data, or answered other data for an operation that is no lifecycle
/// row, is not kept and tells no lock, as today. Every row is built and
/// then judged, so that one run names every row that fails.
#[test]
fn lp1_every_lifecycle_answer_is_kept() {
    use manyhands::{
        canonical::ItemId,
        repository::{
            CommentMutationDto, CommentMutationType, ContextCleanupMutationDto, ItemDtoKind,
            LifecycleCleanupPendingReason, LifecycleCleanupState, LifecycleMutationDto,
            LifecycleMutationType, LocalContextSyncMutationDto, PullRequestClosureMutationDto,
            PullRequestPromotionMutationDto, SynchronizationMutationDto,
        },
        results::PublicationEffect,
    };
    use serde_json::json;

    use crate::desktop::{
        model::lifecycle_lock::{LockKey, LockState},
        services::ReadFailure,
    };

    const ROOT: &str = "/fixture/a";
    const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5KD0";
    const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5KE0";
    /// The operation the rows list for the item, or none do.
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";
    const UNLISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY2";

    let root = || PathBuf::from(ROOT);
    let item = |text: &str| -> ItemId { text.parse().unwrap() };
    let operation_of = |text: &str| OperationId::parse(text).unwrap();
    let close = || Intent::TicketClose {
        root: root(),
        id: item(TICKET),
    };
    let promote = || Intent::DocumentPromote {
        root: root(),
        id: item(DOCUMENT),
    };
    let withdraw = || Intent::TicketWithdrawClosure {
        root: root(),
        id: item(TICKET),
    };
    let clean_up = |text: &str, kind: ItemDtoKind| Intent::ContextCleanup {
        root: root(),
        id: item(text),
        kind,
    };
    let resume = |text: &str| Intent::OperationResume {
        root: root(),
        operation_id: operation_of(text),
    };

    // The data variants, each as a finished record stores it.
    let direct =
        |kind: ItemDtoKind, item_id: &str, pending: Option<LifecycleCleanupPendingReason>| {
            MutationDataDto::Lifecycle(Box::new(LifecycleMutationDto {
                r#type: LifecycleMutationType::Lifecycle,
                kind,
                item_id: item_id.to_owned(),
                recording: None,
                checkpoint_oid: None,
                integration: None,
                integration_oid: None,
                publication: None,
                publication_oid: None,
                publication_pending: None,
                cleanup: pending.map(|_| LifecycleCleanupState::Pending),
                cleanup_pending: pending,
                blockers: Vec::new(),
                made_ready: None,
                made_ready_state: None,
            }))
        };
    let branch = |action: &str| {
        MutationDataDto::PullRequestClosure(Box::new(
            PullRequestClosureMutationDto::from_stored_for_testing(&json!({
                "type": "pull_request_closure",
                "action": action,
                "closure": {"recording": "recorded", "closed_at": null},
                "checkpoint_oid": null,
                "publication": "published",
                "retired_context": null,
                "pull_request": null,
                "blockers": [],
            }))
            .expect("a pull-request closure's data"),
        ))
    };
    let promotion = |item_id: &str| {
        MutationDataDto::PullRequestPromotion(Box::new(
            PullRequestPromotionMutationDto::from_stored_for_testing(&json!({
                "type": "pull_request_promotion",
                "item_id": item_id,
                "publication": "published",
                "primary_holds": false,
                "pull_request": null,
                "blockers": [],
            }))
            .expect("a pull-request promotion's data"),
        ))
    };
    let cleanup_of = |item_id: &str, kind: &str| {
        MutationDataDto::ContextCleanup(Box::new(
            ContextCleanupMutationDto::from_stored_for_testing(&json!({
                "type": "context_cleanup",
                "item_id": item_id,
                "kind": kind,
                "operation_id": LISTED,
                "remote_branch": null,
                "pending": null,
                "configuration": null,
            }))
            .expect("a cleanup's data"),
        ))
    };
    let cleanup = |item_id: &str| cleanup_of(item_id, "ticket");
    let host = || {
        MutationDataDto::Synchronization(SynchronizationMutationDto {
            host: "git.example.invalid".to_owned(),
            port: 22,
            presented_algorithm: "ssh-ed25519".to_owned(),
            presented_fingerprint: "SHA256:fixture".to_owned(),
            pinned_algorithm: None,
            pinned_fingerprint: None,
        })
    };
    let conflict = || {
        MutationDataDto::SynchronizationConflict(SynchronizationConflictMutationDto {
            r#type: SynchronizationConflictType::SynchronizationConflict,
            conflict: ConflictNextDto {
                operation_id: UNLISTED.to_owned(),
                next_action: ConflictNextAction::Resolve,
            },
        })
    };
    let comment = || {
        MutationDataDto::Comment(CommentMutationDto {
            r#type: CommentMutationType::Comment,
            item_id: TICKET.to_owned(),
            comment_id: OTHER.to_owned(),
            parent_id: None,
            created_by: None,
            synchronization_id: UNLISTED.to_owned(),
            publication: PublicationEffect::Published,
            pending_reason: None,
            conflict: None,
            primary_merge_conflict: None,
        })
    };
    let local_sync = || {
        MutationDataDto::LocalContextSync(
            serde_json::from_value::<LocalContextSyncMutationDto>(json!({
                "type": "local_context_sync",
                "item_id": TICKET,
                "kind": "ticket",
                "operation_id": null,
                "resolution_request_id": null,
                "required_request_id": null,
                "result_oid": null,
                "state": "complete",
                "reason": "none",
                "next_action": "none",
                "eligibility": null,
                "cancel_acknowledged": false,
            }))
            .expect("a local synchronization's data"),
        )
    };
    let answered =
        |data: Option<MutationDataDto>, scope_item: Option<&str>, operation: Option<&str>| {
            let mut envelope = Envelope::<MutationDataDto>::mutation(
                "operation resume",
                Scope {
                    item_id: scope_item.map(str::to_owned),
                    ..Scope::default()
                },
                Outcome::Partial,
                ResultCode::RecoveryRequired,
            );
            envelope.operation_id = operation.map(str::to_owned);
            envelope.data = data;
            envelope
        };

    /// Whether the rows list a lifecycle row of `TICKET` as `LISTED`, or
    /// were read and failed, or nothing was read.
    #[derive(Clone, Copy)]
    enum Rows {
        Listed,
        /// The listed row is a withdraw's: its request's command names it.
        ListedWithdraw,
        /// The listed row is a cleanup's, of the ticket.
        ListedCleanup,
        Failed,
        Unread,
    }
    struct Row {
        name: &'static str,
        intent: Intent,
        rows: Rows,
        answer: Envelope<MutationDataDto>,
        /// The item the lock is told of; `None`: the answer is not kept.
        kept: Option<&'static str>,
    }
    let rows = vec![
        // K1, K2 (exempt): a direct close's or promotion's own answer, a
        // resume's with `Lifecycle` data, a retry's.
        Row {
            name: "K1 close, own, Lifecycle data",
            intent: close(),
            rows: Rows::Unread,
            answer: answered(Some(direct(ItemDtoKind::Ticket, TICKET, None)), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K1 close, resume of a listed row, Lifecycle data",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(
                Some(direct(ItemDtoKind::Ticket, TICKET, None)),
                None,
                Some(LISTED),
            ),
            kept: Some(TICKET),
        },
        Row {
            name: "K2 promote, own, Lifecycle data",
            intent: promote(),
            rows: Rows::Unread,
            answer: answered(
                Some(direct(ItemDtoKind::Document, DOCUMENT, None)),
                None,
                None,
            ),
            kept: Some(DOCUMENT),
        },
        // K8 (exempt): the item is the data's, else the intent's.
        Row {
            name: "K8 close, own, no data: the intent's item",
            intent: close(),
            rows: Rows::Unread,
            answer: answered(None, None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K8 promote, own, no data: the intent's item",
            intent: promote(),
            rows: Rows::Unread,
            answer: answered(None, None, None),
            kept: Some(DOCUMENT),
        },
        Row {
            name: "K8 close, resume, Lifecycle data of another item: the data's item",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(direct(ItemDtoKind::Ticket, OTHER, None)), None, None),
            kept: Some(OTHER),
        },
        // K3: a pull-request close or new branch: own, kept whatever its
        // data; resumed, kept (today dropped), with the item found.
        Row {
            name: "K3 close, own, PullRequestClosure close",
            intent: close(),
            rows: Rows::Unread,
            answer: answered(Some(branch("close")), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K3 close, own, PullRequestClosure new_branch",
            intent: close(),
            rows: Rows::Unread,
            answer: answered(Some(branch("new_branch")), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K3 resume of a listed row, PullRequestClosure close: the scope's item",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(branch("close")), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K3 resume of a listed row, PullRequestClosure new_branch",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(branch("new_branch")), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        // K9: the item of a resumed branch record has no `item_id` of its
        // own: the scope's, else the lock row of its operation, and still
        // the scope's after a failed rows read.
        Row {
            name: "K9 resume, PullRequestClosure, the lock row's item",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(branch("close")), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K9 resume, PullRequestClosure, the scope's item after a failed rows read",
            intent: resume(LISTED),
            rows: Rows::Failed,
            answer: answered(Some(branch("close")), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K9 resume, PullRequestClosure, the scope's item, nothing read",
            intent: resume(LISTED),
            rows: Rows::Unread,
            answer: answered(Some(branch("close")), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        // K4, K10: a pull-request promote, own and resumed; the data names
        // the item.
        Row {
            name: "K4 promote, own, PullRequestPromotion",
            intent: promote(),
            rows: Rows::Unread,
            answer: answered(Some(promotion(DOCUMENT)), None, None),
            kept: Some(DOCUMENT),
        },
        Row {
            name: "K4 resume of a listed row, PullRequestPromotion",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(promotion(DOCUMENT)), None, Some(LISTED)),
            kept: Some(DOCUMENT),
        },
        Row {
            name: "K10 resume, PullRequestPromotion, after a failed rows read",
            intent: resume(LISTED),
            rows: Rows::Failed,
            answer: answered(Some(promotion(DOCUMENT)), None, Some(LISTED)),
            kept: Some(DOCUMENT),
        },
        // K5, K11: a withdraw, own: kept whatever its data; its item the
        // intent's, else the data's or the scope's.
        Row {
            name: "K5 withdraw, own, PullRequestClosure withdraw",
            intent: withdraw(),
            rows: Rows::Unread,
            answer: answered(Some(branch("withdraw")), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K5 withdraw, own, Lifecycle data (a blocked stop)",
            intent: withdraw(),
            rows: Rows::Unread,
            answer: answered(Some(direct(ItemDtoKind::Ticket, TICKET, None)), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K5 withdraw, own, Synchronization (a host stop)",
            intent: withdraw(),
            rows: Rows::Unread,
            answer: answered(Some(host()), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K11 withdraw, own, no data: the intent's item",
            intent: withdraw(),
            rows: Rows::Unread,
            answer: answered(None, None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K11 withdraw, own, the scope's item over the intent's",
            intent: withdraw(),
            rows: Rows::Unread,
            answer: answered(Some(branch("withdraw")), Some(OTHER), None),
            kept: Some(OTHER),
        },
        // K5, K7a, K11: a resume of a withdraw's listed row (its request's
        // command names it): kept with PullRequestClosure data, with the
        // `Lifecycle` data of a blocked stop or a refused consent, and with a
        // child's conflict or a host stop; the item by LP1.
        Row {
            name: "K5 resume of a withdraw's row, PullRequestClosure withdraw",
            intent: resume(LISTED),
            rows: Rows::ListedWithdraw,
            answer: answered(Some(branch("withdraw")), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K5 resume of a withdraw's row, Lifecycle data naming its item",
            intent: resume(LISTED),
            rows: Rows::ListedWithdraw,
            answer: answered(
                Some(direct(ItemDtoKind::Ticket, TICKET, None)),
                None,
                Some(LISTED),
            ),
            kept: Some(TICKET),
        },
        Row {
            name: "K11 resume of a withdraw's row, the lock row's item",
            intent: resume(LISTED),
            rows: Rows::ListedWithdraw,
            answer: answered(Some(branch("withdraw")), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K11 resume of a withdraw's row, the scope's item after a failed rows read",
            intent: resume(LISTED),
            rows: Rows::Failed,
            answer: answered(Some(branch("withdraw")), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K7a resume of a withdraw's row, SynchronizationConflict",
            intent: resume(LISTED),
            rows: Rows::ListedWithdraw,
            answer: answered(Some(conflict()), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K7a resume of a withdraw's row, Synchronization (a host stop)",
            intent: resume(LISTED),
            rows: Rows::ListedWithdraw,
            answer: answered(Some(host()), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        // A cleanup's data (K6, K12): a resume answered it is kept, its item
        // the data's.
        Row {
            name: "K6 resume of a listed row, ContextCleanup",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(cleanup(TICKET)), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        // K6, K12: a cleanup, own: kept whatever its data, a host stop and
        // blockers among it; its item the data's, else the scope's, else
        // the intent's, of a ticket or of a document.
        Row {
            name: "K6 cleanup, own, ContextCleanup",
            intent: clean_up(TICKET, ItemDtoKind::Ticket),
            rows: Rows::Unread,
            answer: answered(Some(cleanup(TICKET)), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K6 cleanup, own, Synchronization (a host stop)",
            intent: clean_up(TICKET, ItemDtoKind::Ticket),
            rows: Rows::Unread,
            answer: answered(Some(host()), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K6 cleanup, own, Lifecycle data (blockers)",
            intent: clean_up(TICKET, ItemDtoKind::Ticket),
            rows: Rows::Unread,
            answer: answered(Some(direct(ItemDtoKind::Ticket, TICKET, None)), None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K6 cleanup, own, no data",
            intent: clean_up(TICKET, ItemDtoKind::Ticket),
            rows: Rows::Unread,
            answer: answered(None, None, None),
            kept: Some(TICKET),
        },
        Row {
            name: "K12 cleanup, own, ContextCleanup: the data's item over the intent's",
            intent: clean_up(TICKET, ItemDtoKind::Ticket),
            rows: Rows::Unread,
            answer: answered(Some(cleanup(OTHER)), None, None),
            kept: Some(OTHER),
        },
        Row {
            name: "K12 cleanup, own, no data: the scope's item over the intent's",
            intent: clean_up(TICKET, ItemDtoKind::Ticket),
            rows: Rows::Unread,
            answer: answered(None, Some(OTHER), None),
            kept: Some(OTHER),
        },
        Row {
            name: "K12 a document's cleanup, own, no data: the intent's item",
            intent: clean_up(DOCUMENT, ItemDtoKind::Document),
            rows: Rows::Unread,
            answer: answered(None, None, None),
            kept: Some(DOCUMENT),
        },
        Row {
            name: "K12 a document's cleanup, own, ContextCleanup",
            intent: clean_up(DOCUMENT, ItemDtoKind::Document),
            rows: Rows::Unread,
            answer: answered(Some(cleanup_of(DOCUMENT, "document")), None, None),
            kept: Some(DOCUMENT),
        },
        // K6, K7a, K12: a resume of a cleanup's listed row (its request's
        // command names it): kept with its data, with a host stop and with
        // none of the other data; the item by LP1.
        Row {
            name: "K6 resume of a cleanup's row, ContextCleanup",
            intent: resume(LISTED),
            rows: Rows::ListedCleanup,
            answer: answered(Some(cleanup(TICKET)), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K12 resume of a cleanup's row, the data's item",
            intent: resume(LISTED),
            rows: Rows::ListedCleanup,
            answer: answered(Some(cleanup(OTHER)), None, Some(LISTED)),
            kept: Some(OTHER),
        },
        Row {
            name: "K7a resume of a cleanup's row, Synchronization (a host stop)",
            intent: resume(LISTED),
            rows: Rows::ListedCleanup,
            answer: answered(Some(host()), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K17 resume of a cleanup's row, no data (busy): Resumed",
            intent: resume(LISTED),
            rows: Rows::ListedCleanup,
            answer: {
                let mut busy = answered(None, Some(TICKET), Some(LISTED));
                busy.outcome = Outcome::Blocked;
                busy.code = ResultCode::Busy;
                busy
            },
            kept: None,
        },
        // K7a (decision 11, Ruling 6a-7): a resume of a listed lifecycle
        // row answered with a child's conflict or a host stop is kept, its
        // item the row's; with no data it is not.
        Row {
            name: "K7a resume of a listed row, SynchronizationConflict",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(conflict()), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K7a resume of a listed row, Synchronization (a host stop)",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(host()), None, Some(LISTED)),
            kept: Some(TICKET),
        },
        Row {
            name: "K7a resume of a listed row, SynchronizationConflict, the scope's item",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(conflict()), Some(TICKET), Some(LISTED)),
            kept: Some(TICKET),
        },
        // K7, K17 (exempt): no lifecycle row, or no data: not kept, no lock
        // told.
        Row {
            name: "K7 resume of an unlisted operation, SynchronizationConflict",
            intent: resume(UNLISTED),
            rows: Rows::Listed,
            answer: answered(Some(conflict()), None, Some(UNLISTED)),
            kept: None,
        },
        Row {
            name: "K7 resume of an unlisted operation, Synchronization",
            intent: resume(UNLISTED),
            rows: Rows::Listed,
            answer: answered(Some(host()), None, Some(UNLISTED)),
            kept: None,
        },
        Row {
            name: "K7 resume of an unlisted operation, Comment",
            intent: resume(UNLISTED),
            rows: Rows::Listed,
            answer: answered(Some(comment()), Some(TICKET), Some(UNLISTED)),
            kept: None,
        },
        Row {
            name: "K7 resume of an unlisted operation, LocalContextSync",
            intent: resume(UNLISTED),
            rows: Rows::Listed,
            answer: answered(Some(local_sync()), Some(TICKET), Some(UNLISTED)),
            kept: None,
        },
        Row {
            name: "K7 resume with the rows unread, SynchronizationConflict",
            intent: resume(LISTED),
            rows: Rows::Unread,
            answer: answered(Some(conflict()), None, Some(LISTED)),
            kept: None,
        },
        Row {
            name: "K7 resume of an unlisted operation, no data",
            intent: resume(UNLISTED),
            rows: Rows::Listed,
            answer: answered(None, None, Some(UNLISTED)),
            kept: None,
        },
        Row {
            name: "K17 resume of a listed row, no data (recovery required): Resumed",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(None, Some(TICKET), Some(LISTED)),
            kept: None,
        },
        Row {
            name: "K17 resume of a listed row, no data (busy): Resumed",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: {
                let mut busy = answered(None, Some(TICKET), Some(LISTED));
                busy.outcome = Outcome::Blocked;
                busy.code = ResultCode::Busy;
                busy
            },
            kept: None,
        },
        // LP1's search for the item, in its order: the data's `item_id`,
        // else the scope's, else the lock row's, else the intent's. Each
        // row names two that differ.
        Row {
            name: "order: the scope's item over the lock row's",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(branch("close")), Some(OTHER), Some(LISTED)),
            kept: Some(OTHER),
        },
        Row {
            name: "order: the data's item over the scope's",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(
                Some(direct(ItemDtoKind::Ticket, OTHER, None)),
                Some(DOCUMENT),
                Some(LISTED),
            ),
            kept: Some(OTHER),
        },
        Row {
            name: "order: a promotion's data item over the scope's",
            intent: resume(LISTED),
            rows: Rows::Listed,
            answer: answered(Some(promotion(DOCUMENT)), Some(OTHER), Some(LISTED)),
            kept: Some(DOCUMENT),
        },
        Row {
            name: "order: the scope's item over the intent's",
            intent: close(),
            rows: Rows::Unread,
            answer: answered(Some(branch("close")), Some(OTHER), None),
            kept: Some(OTHER),
        },
        Row {
            name: "order: the data's item over the scope's and the intent's",
            intent: close(),
            rows: Rows::Unread,
            answer: answered(
                Some(direct(ItemDtoKind::Ticket, OTHER, None)),
                Some(DOCUMENT),
                None,
            ),
            kept: Some(OTHER),
        },
    ];

    let mut failures = Vec::new();
    for row in rows {
        let mut operations = Operations::default();
        let listed = OperationDto {
            operation_id: Some(LISTED.to_owned()),
            item_id: Some(TICKET.to_owned()),
            // `confirmed` does not lock: only an answer does, here.
            state: "confirmed".to_owned(),
            ..operation(
                OperationFamily::Remote,
                OperationAction::Close,
                Some(OperationNextAction::Resume),
            )
        };
        let withdrawn = OperationDto {
            attribution: manyhands::repository::OperationAttributionDto {
                command: Some("ticket withdraw-closure".to_owned()),
                ..Default::default()
            },
            ..listed.clone()
        };
        let cleaned = OperationDto {
            attribution: manyhands::repository::OperationAttributionDto {
                command: Some("context cleanup".to_owned()),
                ..Default::default()
            },
            ..listed.clone()
        };
        match row.rows {
            Rows::ListedCleanup => operations
                .locks_mut()
                .rows_read(ROOT, &ReadResult::Ok(list(vec![cleaned]))),
            Rows::Listed => operations
                .locks_mut()
                .rows_read(ROOT, &ReadResult::Ok(list(vec![listed]))),
            Rows::ListedWithdraw => operations
                .locks_mut()
                .rows_read(ROOT, &ReadResult::Ok(list(vec![withdrawn]))),
            Rows::Failed => operations.locks_mut().rows_read(
                ROOT,
                &ReadResult::Failed(ReadFailure {
                    code: ResultCode::RepositoryNotRegistered,
                    recovery: Vec::new(),
                }),
            ),
            Rows::Unread => {}
        }
        let mut queued = request(1);
        queued.intent = row.intent;
        let id = queued.id;
        let sent = row.answer.operation_id.clone();
        operations.apply(WorkerEvent::Queued(queued));
        operations.apply(WorkerEvent::Started(id));
        operations.apply(WorkerEvent::Finished(id, Box::new(row.answer)));

        let kept = operations.lifecycle_answer(id);
        let state = |item: &str| {
            operations
                .locks()
                .state(&LockKey::new(ROOT, item), false, false)
        };
        let mut wrong = Vec::new();
        match row.kept {
            Some(told) => {
                match kept {
                    Some(answer) if answer.operation_id == sent => {}
                    Some(_) => wrong.push("kept another answer".to_owned()),
                    None => wrong.push("the answer was not kept".to_owned()),
                }
                for candidate in [TICKET, DOCUMENT, OTHER] {
                    let expected = if candidate == told {
                        LockState::Awaiting
                    } else {
                        LockState::Open
                    };
                    let found = state(candidate);
                    if found != expected {
                        wrong.push(format!("the lock of {candidate} reads {found:?}"));
                    }
                }
            }
            None => {
                if kept.is_some() {
                    wrong.push("the answer was kept".to_owned());
                }
                for candidate in [TICKET, DOCUMENT, OTHER] {
                    let found = state(candidate);
                    if found != LockState::Open {
                        wrong.push(format!("the lock of {candidate} reads {found:?}"));
                    }
                }
            }
        }
        if !wrong.is_empty() {
            failures.push(format!("{}: {}", row.name, wrong.join("; ")));
        }
    }

    // K13, K14: `Lifecycle` data's tidy-up stop exempts its row (L-4); a
    // branch record's answer, with no `LifecycleMutationDto`, leaves the
    // exemption standing and the item awaiting its rows.
    let mut operations = Operations::default();
    let row = |updated: &str| OperationDto {
        operation_id: Some(LISTED.to_owned()),
        item_id: Some(TICKET.to_owned()),
        state: "integrated".to_owned(),
        updated_at: Some(updated.to_owned()),
        ..operation(
            OperationFamily::Remote,
            OperationAction::Close,
            Some(OperationNextAction::Resume),
        )
    };
    let key = LockKey::new(ROOT, TICKET);
    let mut tidy_up = request(2);
    tidy_up.intent = close();
    let tidy_id = tidy_up.id;
    operations.apply(WorkerEvent::Queued(tidy_up));
    operations.apply(WorkerEvent::Started(tidy_id));
    operations.apply(WorkerEvent::Finished(
        tidy_id,
        Box::new(answered(
            Some(direct(
                ItemDtoKind::Ticket,
                TICKET,
                Some(LifecycleCleanupPendingReason::ContextChanged),
            )),
            None,
            None,
        )),
    ));
    let read_rows = |operations: &mut Operations| {
        operations
            .locks_mut()
            .rows_read(ROOT, &ReadResult::Ok(list(vec![row("t1")])));
    };
    read_rows(&mut operations);
    let untidied = |operations: &Operations| {
        matches!(
            operations.locks().state(&key, false, false),
            LockState::Untidied(_)
        )
    };
    if !untidied(&operations) {
        failures.push("K13: a tidy-up stop's answer does not exempt its row".to_owned());
    }
    let mut resumed = request(3);
    resumed.intent = resume(LISTED);
    let resumed_id = resumed.id;
    operations.apply(WorkerEvent::Queued(resumed));
    operations.apply(WorkerEvent::Started(resumed_id));
    operations.apply(WorkerEvent::Finished(
        resumed_id,
        Box::new(answered(Some(branch("close")), Some(TICKET), Some(LISTED))),
    ));
    if operations.locks().state(&key, false, false) != LockState::Awaiting {
        failures.push("K14: a resumed branch record's answer leaves the item open".to_owned());
    }
    read_rows(&mut operations);
    if !untidied(&operations) {
        failures.push("K14: a branch record's answer ended an exemption it did not set".to_owned());
    }

    // K15: as K14, a withdraw's own answer, which carries no
    // `LifecycleMutationDto`, leaves the exemption standing and the item
    // awaiting its rows.
    let mut withdrawn = request(5);
    withdrawn.intent = withdraw();
    let withdrawn_id = withdrawn.id;
    operations.apply(WorkerEvent::Queued(withdrawn));
    operations.apply(WorkerEvent::Started(withdrawn_id));
    operations.apply(WorkerEvent::Finished(
        withdrawn_id,
        Box::new(answered(Some(branch("withdraw")), Some(TICKET), None)),
    ));
    if operations.locks().state(&key, false, false) != LockState::Awaiting {
        failures.push("K15: a withdraw's answer leaves the item open".to_owned());
    }
    read_rows(&mut operations);
    if !untidied(&operations) {
        failures.push("K15: a withdraw's answer ended an exemption it did not set".to_owned());
    }

    // K16: as K14, a cleanup's own answer carries no `LifecycleMutationDto`,
    // so it leaves the exemption standing and the item awaiting its rows.
    let mut cleaned = request(7);
    cleaned.intent = clean_up(TICKET, ItemDtoKind::Ticket);
    let cleaned_id = cleaned.id;
    operations.apply(WorkerEvent::Queued(cleaned));
    operations.apply(WorkerEvent::Started(cleaned_id));
    operations.apply(WorkerEvent::Finished(
        cleaned_id,
        Box::new(answered(Some(cleanup(TICKET)), None, None)),
    ));
    if operations.locks().state(&key, false, false) != LockState::Awaiting {
        failures.push("K16: a cleanup's answer leaves the item open".to_owned());
    }
    read_rows(&mut operations);
    if !untidied(&operations) {
        failures.push("K16: a cleanup's answer ended an exemption it did not set".to_owned());
    }

    // A resend: the same request queued again drops its answer until the
    // next one lands, which is kept as the first was.
    let mut again = request(4);
    again.intent = close();
    let again_id = again.id;
    let mut resent = Operations::default();
    resent.apply(WorkerEvent::Queued(again.clone()));
    resent.apply(WorkerEvent::Finished(
        again_id,
        Box::new(answered(Some(branch("close")), None, None)),
    ));
    resent.apply(WorkerEvent::Queued(again));
    if resent.lifecycle_answer(again_id).is_some() {
        failures.push("a resend: the earlier answer stays while it runs again".to_owned());
    }
    resent.apply(WorkerEvent::Started(again_id));
    resent.apply(WorkerEvent::Finished(
        again_id,
        Box::new(answered(Some(branch("new_branch")), None, None)),
    ));
    if resent.lifecycle_answer(again_id).is_none() {
        failures.push("a resend: its answer was not kept".to_owned());
    }
    // The same for a withdraw's resend (K5).
    let mut again = request(6);
    again.intent = withdraw();
    let again_id = again.id;
    let mut resent = Operations::default();
    resent.apply(WorkerEvent::Queued(again.clone()));
    resent.apply(WorkerEvent::Finished(
        again_id,
        Box::new(answered(Some(branch("withdraw")), None, None)),
    ));
    resent.apply(WorkerEvent::Queued(again));
    if resent.lifecycle_answer(again_id).is_some() {
        failures
            .push("a withdraw's resend: the earlier answer stays while it runs again".to_owned());
    }
    resent.apply(WorkerEvent::Started(again_id));
    resent.apply(WorkerEvent::Finished(
        again_id,
        Box::new(answered(Some(branch("withdraw")), None, None)),
    ));
    if resent.lifecycle_answer(again_id).is_none() {
        failures.push("a withdraw's resend: its answer was not kept".to_owned());
    }

    // The same for a cleanup's resend (K6).
    let mut again = request(8);
    again.intent = clean_up(TICKET, ItemDtoKind::Ticket);
    let again_id = again.id;
    let mut resent = Operations::default();
    resent.apply(WorkerEvent::Queued(again.clone()));
    resent.apply(WorkerEvent::Finished(
        again_id,
        Box::new(answered(Some(cleanup(TICKET)), None, None)),
    ));
    resent.apply(WorkerEvent::Queued(again));
    if resent.lifecycle_answer(again_id).is_some() {
        failures
            .push("a cleanup's resend: the earlier answer stays while it runs again".to_owned());
    }
    resent.apply(WorkerEvent::Started(again_id));
    resent.apply(WorkerEvent::Finished(
        again_id,
        Box::new(answered(Some(cleanup(TICKET)), None, None)),
    ));
    if resent.lifecycle_answer(again_id).is_none() {
        failures.push("a cleanup's resend: its answer was not kept".to_owned());
    }

    assert!(
        failures.is_empty(),
        "LP1's rows that fail:\n{}",
        failures.join("\n")
    );
}

/// Design Part K's LP3 (R-25): a listed row's verb is `Withdraw` when its
/// request's command is `ticket withdraw-closure`, `Cleanup` when it is
/// `context cleanup`, and otherwise `Close` or `Promote` by its action; a
/// row with no command (a withdraw listed before its reservation row
/// exists) reads as a close (K-11). The verb is on the row (K98 to K103), on
/// the lock's row (K105, K106) and on `ResumeLifecycle` (K104). Every row is
/// built and then judged, so one run names every row that fails.
#[test]
fn lp3_rows_carry_their_verb() {
    use manyhands::repository::{ItemDtoKind, OperationAttributionDto};

    use crate::desktop::{
        lifecycle_places_tests::derived,
        model::{
            activity::rows::{ActivityAction, RowKey},
            lifecycle_lock::LockKey,
            operations::LifecycleRow,
        },
        services::requests::LifecycleVerb,
    };

    const ROOT: &str = "/fixture/a";
    const ITEM: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

    let table = [
        (
            "K98 close, ticket close",
            OperationAction::Close,
            Some("ticket close"),
            ItemDtoKind::Ticket,
            LifecycleVerb::Close,
        ),
        (
            "K99 close, command null (K-11)",
            OperationAction::Close,
            None,
            ItemDtoKind::Ticket,
            LifecycleVerb::Close,
        ),
        (
            "K100 close, ticket withdraw-closure",
            OperationAction::Close,
            Some("ticket withdraw-closure"),
            ItemDtoKind::Ticket,
            LifecycleVerb::Withdraw,
        ),
        (
            "K101 close, context cleanup",
            OperationAction::Close,
            Some("context cleanup"),
            ItemDtoKind::Ticket,
            LifecycleVerb::Cleanup,
        ),
        (
            "K102 promote, document promote",
            OperationAction::Promote,
            Some("document promote"),
            ItemDtoKind::Document,
            LifecycleVerb::Promote,
        ),
        (
            "K102 promote, command null",
            OperationAction::Promote,
            None,
            ItemDtoKind::Document,
            LifecycleVerb::Promote,
        ),
        (
            "K103 promote, context cleanup",
            OperationAction::Promote,
            Some("context cleanup"),
            ItemDtoKind::Document,
            LifecycleVerb::Cleanup,
        ),
    ];
    let mut failures: Vec<String> = Vec::new();
    for (name, action, command, kind, verb) in table {
        let listed = OperationDto {
            operation_id: Some(LISTED.to_owned()),
            item_id: Some(ITEM.to_owned()),
            state: "integrated".to_owned(),
            attribution: OperationAttributionDto {
                command: command.map(str::to_owned),
                ..Default::default()
            },
            ..operation(
                OperationFamily::Remote,
                action,
                Some(OperationNextAction::Resume),
            )
        };
        let mut check = |what: &str, found: String, expected: String| {
            if found != expected {
                failures.push(format!(
                    "{name}: {what}: found {found}, expected {expected}"
                ));
            }
        };

        // The row.
        check(
            "the row's kind and verb",
            format!(
                "{:?}",
                LifecycleRow::of(&listed).map(|row| (row.kind, row.verb))
            ),
            format!("{:?}", Some((kind, verb))),
        );

        let mut operations = Operations::default();
        let stamp = operations.load_pending(ROOT.to_owned());
        operations.apply_pending(stamp, ReadResult::Ok(list(vec![listed])));

        // The lock's row: its verb, kind and item, and who holds the item.
        check(
            "the lock's row",
            format!("{:?}", operations.locks().item_of(ROOT, LISTED)),
            format!("{:?}", Some((verb, kind, ITEM))),
        );
        check(
            "who holds the item",
            format!(
                "{:?}",
                operations
                    .locks()
                    .held(&LockKey::new(ROOT, ITEM), None)
                    .verb
            ),
            format!("{:?}", Some(verb)),
        );

        // `ResumeLifecycle` carries the verb, and rebuilds the row.
        let resume = derived(&operations, false)
            .into_iter()
            .find(|row| {
                row.key
                    == RowKey::Pending {
                        root: ROOT.to_owned(),
                        operation: LISTED.to_owned(),
                    }
            })
            .and_then(|row| row.button)
            .map(|offer| offer.action);
        check(
            "ResumeLifecycle",
            format!("{resume:?}"),
            format!(
                "{:?}",
                Some(ActivityAction::ResumeLifecycle {
                    root: ROOT.to_owned(),
                    kind,
                    item: ITEM.to_owned(),
                    operation: LISTED.to_owned(),
                    verb,
                })
            ),
        );
    }

    assert!(
        failures.is_empty(),
        "LP3's rows that fail:\n{}",
        failures.join("\n")
    );
}

/// The rows Activity derives over `operations`: every item's title is
/// "Plan", the repository's folder is `a`, and `running` says whether every
/// item's lifecycle is in flight in the worker. `pull_request` is the
/// repository's mode.
fn pending_rows(
    operations: &Operations,
    running: bool,
    pull_request: bool,
) -> Vec<crate::desktop::model::activity::rows::Derived> {
    use manyhands::{canonical::ItemId, repository::AuthoringKind};

    use crate::desktop::model::{
        activity::{Inputs, SharingFacts, derive, requests::RequestFacts, states::DraftsInput},
        polling::{KeyId, PollSchedule},
        stamp::RepoKey,
    };

    let schedule = PollSchedule::default();
    let requests = |_: DesktopRequestId| RequestFacts::none();
    let waits = |_: &RepoKey, _: &str| false;
    let title = |_: &RepoKey, _: AuthoringKind, _: &ItemId| Some("Plan".to_owned());
    let primary = |_: &RepoKey| Some("trunk".to_owned());
    let sharing = |_: &RepoKey| SharingFacts {
        pull_request,
        remote: None,
    };
    let unlock = |_: &KeyId| false;
    let running = |_: &RepoKey, _: &ItemId| running;
    let pending = operations.pending_shown();
    derive(&Inputs {
        operations,
        pending: &pending,
        schedule: &schedule,
        repositories: &[],
        drafts: DraftsInput {
            flush_failures: Vec::new(),
            unavailable: None,
            recovered: None,
        },
        requests: &requests,
        conflict_waits: &waits,
        title: &title,
        primary: &primary,
        sharing: &sharing,
        unlock_target: &unlock,
        lifecycle_running: &running,
    })
}

/// Design Part J item 1 and Part K's LP3 and LP5 (K134 to K142): a lifecycle
/// row is named by its command, in each mode, and offers what its command
/// allows. A close, a withdraw and a cleanup are `Close` rows and a promote
/// and a cleanup of a document are `Promote` rows; the command tells them
/// apart (R-25). The row says "Closing", "Approving", "Withdrawing the
/// closure of" or "Cleaning up" with the item's name (a direct close's and
/// promote's words are today's, K141), and a stranded cleanup says it
/// stopped, not that it didn't finish (K140). Resume is offered where the
/// row has a next action (a lifecycle row, which says "Still running…" while
/// the item's lifecycle is in flight here); Abandon… only for a cleanup row
/// with an operation ID that this process has not queued or running, at
/// `confirmed`, at `remote_deleting` and at `abandoned` when stranded (LP5,
/// R-37, Baseline Fact 27: the library lists an `abandoned` cleanup only
/// while its reservation row is stranded, so every listed one is stranded
/// for the words; a holder that still works under it is never taken from, so
/// Abandon is not offered for it: Ruling 13-1a). The rows are built as `read/status.rs` lists them, and
/// every row is built and then judged, so one run names every row that
/// fails.
#[test]
fn lifecycle_rows_say_their_verb_and_offer_its_actions() {
    use manyhands::repository::OperationAttributionDto;

    use crate::desktop::model::activity::{
        copy::{ABANDON, RESUME},
        lifecycle_lines::STILL_RUNNING,
        rows::RowKey,
    };

    const ROOT: &str = "/fixture/a";
    const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5KD0";
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

    struct Case {
        name: &'static str,
        action: OperationAction,
        command: Option<&'static str>,
        state: &'static str,
        next: Option<OperationNextAction>,
        operation_id: bool,
        /// Whether a holder works under the row (`attribution.live`).
        live: Option<bool>,
        /// Whether this process has the item's lifecycle queued or running.
        running: bool,
        /// The row's title in a direct repository, and in a pull-request one.
        titles: [&'static str; 2],
        offers: &'static [&'static str],
    }
    let resume = Some(OperationNextAction::Resume);
    let closing = ["Closing \u{201c}Plan\u{201d} didn't finish"; 2];
    let approving = [
        "Approving and merging \u{201c}Plan\u{201d} didn't finish",
        "Approving \u{201c}Plan\u{201d} didn't finish",
    ];
    let withdrawing = ["Withdrawing the closure of \u{201c}Plan\u{201d} didn't finish"; 2];
    let cleaning = ["Cleaning up \u{201c}Plan\u{201d} didn't finish"; 2];
    let stopped = ["Cleaning up \u{201c}Plan\u{201d} stopped"; 2];
    let case = |name, action, command, state, next, titles, offers| Case {
        name,
        action,
        command,
        state,
        next,
        operation_id: true,
        live: None,
        running: false,
        titles,
        offers,
    };
    let cleanup = |name, action, state, next, titles, offers| {
        case(
            name,
            action,
            Some("context cleanup"),
            state,
            next,
            titles,
            offers,
        )
    };
    let table = vec![
        // The lifecycle rows that are not a cleanup: Resume, never Abandon
        // (K139, K141, K142).
        case(
            "K141 close, ticket close",
            OperationAction::Close,
            Some("ticket close"),
            "integrating",
            resume,
            closing,
            &[RESUME],
        ),
        case(
            "K141 close, command null",
            OperationAction::Close,
            None,
            "closing",
            resume,
            closing,
            &[RESUME],
        ),
        case(
            "K141 K142 promote, document promote",
            OperationAction::Promote,
            Some("document promote"),
            "integrating",
            resume,
            approving,
            &[RESUME],
        ),
        case(
            "K142 promote, command null",
            OperationAction::Promote,
            None,
            "integrating",
            resume,
            approving,
            &[RESUME],
        ),
        case(
            "K142 withdraw, ticket withdraw-closure",
            OperationAction::Close,
            Some("ticket withdraw-closure"),
            "integrating",
            resume,
            withdrawing,
            &[RESUME],
        ),
        // The cleanup rows (K134 to K140, K142), a ticket's and a document's.
        cleanup(
            "K134 K142 cleanup at confirmed",
            OperationAction::Close,
            "confirmed",
            resume,
            cleaning,
            &[RESUME, ABANDON],
        ),
        cleanup(
            "K134 K142 a document's cleanup at confirmed",
            OperationAction::Promote,
            "confirmed",
            resume,
            cleaning,
            &[RESUME, ABANDON],
        ),
        cleanup(
            "K135 cleanup at remote_deleting",
            OperationAction::Close,
            "remote_deleting",
            resume,
            cleaning,
            &[RESUME, ABANDON],
        ),
        cleanup(
            "K136 K140 cleanup at abandoned, stranded",
            OperationAction::Close,
            "abandoned",
            None,
            stopped,
            &[ABANDON],
        ),
        cleanup(
            "K136 K140 a document's cleanup at abandoned, stranded",
            OperationAction::Promote,
            "abandoned",
            None,
            stopped,
            &[ABANDON],
        ),
        cleanup(
            "K137 cleanup at remote_deleted",
            OperationAction::Close,
            "remote_deleted",
            resume,
            cleaning,
            &[RESUME],
        ),
        cleanup(
            "K137 cleanup at worktree_removing",
            OperationAction::Close,
            "worktree_removing",
            resume,
            cleaning,
            &[RESUME],
        ),
        Case {
            running: true,
            ..cleanup(
                "K138 cleanup at confirmed, running here",
                OperationAction::Close,
                "confirmed",
                resume,
                cleaning,
                &[STILL_RUNNING],
            )
        },
        Case {
            running: true,
            ..cleanup(
                "K138 cleanup at abandoned, queued here",
                OperationAction::Close,
                "abandoned",
                None,
                stopped,
                &[],
            )
        },
        Case {
            live: Some(true),
            ..cleanup(
                "K139a cleanup at abandoned, a holder works under it",
                OperationAction::Close,
                "abandoned",
                None,
                stopped,
                &[],
            )
        },
        Case {
            operation_id: false,
            ..cleanup(
                "K139b cleanup at confirmed, no operation ID",
                OperationAction::Close,
                "confirmed",
                resume,
                cleaning,
                &[],
            )
        },
        Case {
            operation_id: false,
            ..cleanup(
                "K139b cleanup at abandoned, no operation ID",
                OperationAction::Close,
                "abandoned",
                None,
                stopped,
                &[],
            )
        },
    ];

    let mut failures: Vec<String> = Vec::new();
    for case in table {
        for (at, pull_request) in [false, true].into_iter().enumerate() {
            let listed = OperationDto {
                operation_id: case.operation_id.then(|| LISTED.to_owned()),
                item_id: Some(
                    if case.action == OperationAction::Promote {
                        DOCUMENT
                    } else {
                        TICKET
                    }
                    .to_owned(),
                ),
                state: case.state.to_owned(),
                completed_step: Some(case.state.to_owned()),
                attribution: OperationAttributionDto {
                    command: case.command.map(str::to_owned),
                    live: case.live,
                    ..Default::default()
                },
                ..operation(OperationFamily::Remote, case.action, case.next)
            };
            let mut operations = Operations::default();
            let stamp = operations.load_pending(ROOT.to_owned());
            operations.apply_pending(stamp, ReadResult::Ok(list(vec![listed])));
            let rows = pending_rows(&operations, case.running, pull_request);
            let key = RowKey::Pending {
                root: ROOT.to_owned(),
                operation: if case.operation_id {
                    LISTED.to_owned()
                } else {
                    "#0".to_owned()
                },
            };
            let who = format!(
                "{} ({})",
                case.name,
                if pull_request {
                    "pull request"
                } else {
                    "direct"
                }
            );
            let Some(row) = rows.iter().find(|row| row.key == key) else {
                failures.push(format!("{who}: no row"));
                continue;
            };
            if row.title != case.titles[at] {
                failures.push(format!(
                    "{who}: the title is {:?}, expected {:?}",
                    row.title, case.titles[at]
                ));
            }
            let offers: Vec<&str> = row.menu.iter().map(|offer| offer.label.as_str()).collect();
            if offers != case.offers {
                failures.push(format!(
                    "{who}: the offers are {offers:?}, expected {:?}",
                    case.offers
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "the rows that fail:\n{}",
        failures.join("\n")
    );
}

/// Ruling 13-1a (LP4 and LP5): a listed cleanup at `abandoned` is stranded
/// for the words, whoever holds its row: the lock says "Cleanup stopped" and
/// Activity "Cleaning up … stopped" for the same row, with or without a
/// holder that still works under it (`attribution.live`), through the one
/// predicate they share. Only Abandon differs: it is never offered for a
/// live holder's row.
#[test]
fn a_stranded_cleanup_reads_the_same_in_the_lock_and_in_activity() {
    use manyhands::repository::{ItemDtoKind, OperationAttributionDto};

    use crate::desktop::{
        model::{activity::rows::RowKey, lifecycle_lock::LockKey},
        view::item::lock_words_of,
    };

    const ROOT: &str = "/fixture/a";
    const ITEM: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

    let mut failures: Vec<String> = Vec::new();
    for (name, step, live, stopped, abandon) in [
        ("abandoned, no holder", "abandoned", None, true, true),
        (
            "abandoned, a lost holder",
            "abandoned",
            Some(false),
            true,
            true,
        ),
        (
            "abandoned, a holder that works",
            "abandoned",
            Some(true),
            true,
            false,
        ),
        ("confirmed", "confirmed", None, false, true),
        ("remote_deleted", "remote_deleted", None, false, false),
    ] {
        let listed = OperationDto {
            operation_id: Some(LISTED.to_owned()),
            item_id: Some(ITEM.to_owned()),
            state: step.to_owned(),
            attribution: OperationAttributionDto {
                command: Some("context cleanup".to_owned()),
                live,
                ..Default::default()
            },
            ..operation(
                OperationFamily::Remote,
                OperationAction::Close,
                (step != "abandoned").then_some(OperationNextAction::Resume),
            )
        };
        let mut operations = Operations::default();
        let stamp = operations.load_pending(ROOT.to_owned());
        operations.apply_pending(stamp, ReadResult::Ok(list(vec![listed])));
        let held = operations.locks().held(&LockKey::new(ROOT, ITEM), None);
        if held.stopped != stopped
            || (lock_words_of(ItemDtoKind::Ticket, held) == "Cleanup stopped") != stopped
        {
            failures.push(format!("{name}: the lock's stopped is {}", held.stopped));
        }
        let rows = pending_rows(&operations, false, true);
        let key = RowKey::Pending {
            root: ROOT.to_owned(),
            operation: LISTED.to_owned(),
        };
        let title = rows.iter().find(|row| row.key == key).map(|row| &row.title);
        let says_stopped = title.is_some_and(|title| title.ends_with(" stopped"));
        if says_stopped != stopped {
            failures.push(format!("{name}: Activity reads {title:?}"));
        }
        let offers_abandon = rows
            .iter()
            .find(|row| row.key == key)
            .is_some_and(|row| row.menu.iter().any(|offer| offer.label == "Abandon"));
        if offers_abandon != abandon {
            failures.push(format!("{name}: Abandon is offered: {offers_abandon}"));
        }
    }
    assert!(
        failures.is_empty(),
        "the rows that fail:\n{}",
        failures.join("\n")
    );
}

/// A lifecycle's whole run in a root whose path is not valid UTF-8 keeps
/// its lock: Queued, Started, Finished sets Awaiting, and the rows read
/// after turn a tidy-up stop into Untidied. Another root that differs only
/// in invalid bytes, and one holding U+FFFD, are not touched.
#[cfg(unix)]
#[test]
fn a_lifecycle_in_a_non_utf8_root_locks_through_its_answer() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    use manyhands::repository::{
        ItemDtoKind, LifecycleCleanupPendingReason, LifecycleCleanupState, LifecycleMutationDto,
        LifecycleMutationType,
    };

    use crate::desktop::model::{
        lifecycle_lock::{LockKey, LockState},
        stamp::repo_key,
    };

    const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";
    const LISTED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY1";

    let roots = [
        PathBuf::from(OsStr::from_bytes(b"/repos/\xff")),
        PathBuf::from(OsStr::from_bytes(b"/repos/\xfe")),
        PathBuf::from("/repos/\u{FFFD}"),
    ];
    let item = || -> manyhands::canonical::ItemId { TICKET.parse().unwrap() };
    for (at, root) in roots.iter().enumerate() {
        let mut operations = Operations::default();
        let mut queued = request(1);
        queued.intent = Intent::TicketClose {
            root: root.clone(),
            id: item(),
        };
        let id = queued.id;
        operations.apply(WorkerEvent::Queued(queued));
        operations.apply(WorkerEvent::Started(id));
        let mut envelope = Envelope::<MutationDataDto>::mutation(
            "ticket close",
            Scope::default(),
            Outcome::Partial,
            ResultCode::RecoveryRequired,
        );
        envelope.data = Some(MutationDataDto::Lifecycle(Box::new(LifecycleMutationDto {
            r#type: LifecycleMutationType::Lifecycle,
            kind: ItemDtoKind::Ticket,
            item_id: TICKET.to_owned(),
            recording: None,
            checkpoint_oid: None,
            integration: None,
            integration_oid: None,
            publication: None,
            publication_oid: None,
            publication_pending: None,
            cleanup: Some(LifecycleCleanupState::Pending),
            cleanup_pending: Some(LifecycleCleanupPendingReason::ContextChanged),
            blockers: Vec::new(),
            made_ready: None,
            made_ready_state: None,
        })));
        operations.apply(WorkerEvent::Finished(id, Box::new(envelope)));

        for (other, key_root) in roots.iter().enumerate() {
            let key = LockKey::new(&repo_key(key_root), TICKET);
            let expected = if at == other {
                LockState::Awaiting
            } else {
                LockState::Open
            };
            assert_eq!(
                operations.locks().state(&key, false, false),
                expected,
                "answer: root {at} read as {other}"
            );
        }

        let row = OperationDto {
            operation_id: Some(LISTED.to_owned()),
            item_id: Some(TICKET.to_owned()),
            state: "integrated".to_owned(),
            updated_at: Some("t1".to_owned()),
            ..operation(
                OperationFamily::Remote,
                OperationAction::Close,
                Some(OperationNextAction::Resume),
            )
        };
        operations
            .locks_mut()
            .rows_read(&repo_key(root), &ReadResult::Ok(list(vec![row])));
        for (other, key_root) in roots.iter().enumerate() {
            let key = LockKey::new(&repo_key(key_root), TICKET);
            let state = operations.locks().state(&key, false, false);
            assert_eq!(
                matches!(state, LockState::Untidied(_)),
                at == other,
                "rows: root {at} read as {other}: {state:?}"
            );
        }
    }
}
