//! `context cleanup`'s tables, over a ticket and over a document alike. Each
//! lifecycle's own run tests give this module its `Subject`: an enabled
//! repository with one item whose context holds work the primary has not got,
//! and the Git helpers that change only what they name. The tables are the
//! design's CC rows (Part E), and run against a repository with no
//! publication remote unless a row says it has one.
use super::{
    cleanup_observe::{
        CleanupBlocker, ContextCleanupExpectation, ContextCleanupPreflight, ContextCleanupPreview,
        PreviewContextCleanupRequest,
    },
    cleanup_run::{
        CleanupContextRequest, CleanupLifecycle, CleanupRecord, ContextCleanupError,
        ContextCleanupResult, run_cleanup_lifecycle,
    },
    lifecycle::{CancellationProbe, LifecycleRecord, ParentStep},
    record::{CleanupCategory, RemoteBranchOutcome},
    run::Unobserved,
    run_tests::FakeIo,
};
use crate::repository::bridges::abandon::{AbandonableCleanup, CleanupAbandonOutcome};
use crate::{
    canonical::ItemId,
    repository::{
        AuthoringKind, CancellationToken, ContextCleanupInput, FailurePoint, Mutation,
        MutationDataDto, OperationId, PrepareDataDto, PreviewDetailsDto, PreviewEffect,
        RemoteOperationPriority, RemoteOperationTarget, RemoteRefPlan, RemoteReservationOutcome,
        RepositoryService, RequestId,
        keys::SessionCredentials,
        remote::{reservation::RemotePollReservationOutcome, state},
        setup::record::{self as setup_record, SetupKind, SetupRecord},
    },
    results::{Envelope, Outcome, RecoveryActionKind, ResultCode},
};
use git2::Oid;
use std::path::Path;

/// An item whose context holds work the primary does not, in a repository
/// with no publication remote (or with one, for `Subject::remote`).
pub(in super::super) trait Subject {
    type Lifecycle: CleanupLifecycle;
    const KIND: AuthoringKind;
    fn service(&self) -> &RepositoryService;
    fn root(&self) -> &Path;
    fn id(&self) -> ItemId;
    fn repo(&self) -> &git2::Repository;
    /// The item's file, on the context and on the primary.
    fn item_file(&self) -> String;
    /// The primary holds the item as done, with the context's tip an ancestor
    /// of it (a merge commit, or a fast-forward).
    fn merge_into_primary(&self);
    /// The primary holds the item as done by one commit that is not the
    /// context's: a squash, whose entries equal the context's.
    fn squash_into_primary(&self);
    /// The registry's repository ID, and the table of the item's records.
    fn table(&self) -> &'static str;
    /// The publication remote's tracking ref of the item's branch, set to `oid`.
    fn track(&self, oid: Oid);
    /// Commits `bytes` at `path` on the context.
    fn commit_in_context(&self, path: &str, bytes: &str) -> Oid;
    /// An unfinished record of the lifecycle's own verb, a direct `close` or
    /// `promote` stopped right after it was begun, and its operation.
    fn leave_lifecycle_unfinished(&self) -> OperationId;
}

pub(in super::super) fn context_ref<S: Subject>(s: &S) -> String {
    format!(
        "refs/heads/manyhands/{}/{}",
        crate::repository::authoring_kind_segment(&S::KIND),
        s.id()
    )
}
fn worktree<S: Subject>(s: &S) -> std::path::PathBuf {
    s.root()
        .join(".manyhands/worktrees")
        .join(s.id().to_string())
}
pub(in super::super) fn tip<S: Subject>(s: &S) -> Oid {
    s.repo().refname_to_id(&context_ref(s)).unwrap()
}
fn request<S: Subject>(s: &S) -> PreviewContextCleanupRequest {
    PreviewContextCleanupRequest {
        root: s.root().into(),
        kind: S::KIND,
        item_id: s.id(),
    }
}
fn preflight<S: Subject>(s: &S) -> ContextCleanupPreflight {
    s.service().preview_context_cleanup(request(s)).unwrap()
}
pub(in super::super) fn ready<S: Subject>(s: &S) -> ContextCleanupPreview {
    match preflight(s) {
        ContextCleanupPreflight::Ready(preview) => preview,
        other => panic!("not ready: {other:?}"),
    }
}
fn blockers<S: Subject>(s: &S) -> Vec<CleanupBlocker> {
    match preflight(s) {
        ContextCleanupPreflight::Blocked { blockers } => blockers,
        other => panic!("not blocked: {other:?}"),
    }
}
fn mutation<S: Subject>(s: &S, id: ItemId) -> Mutation {
    Mutation::ContextCleanup(ContextCleanupInput {
        root: s.root().into(),
        id,
    })
}
fn prepared<S: Subject>(s: &S) -> Envelope<PrepareDataDto> {
    s.service().prepare(&mutation(s, s.id()))
}
/// How many records of the item's table the registry holds.
fn records<S: Subject>(s: &S) -> i64 {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        Ok(tx
            .query_row(
                &format!("SELECT count(*) FROM {} WHERE repository_id=?1", s.table()),
                [id],
                |row| row.get(0),
            )
            .unwrap())
    })
    .unwrap()
}
pub(in super::super) fn stored<S: Subject>(
    s: &S,
    op: OperationId,
) -> <S::Lifecycle as CleanupLifecycle>::Record {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        <S::Lifecycle as CleanupLifecycle>::read_record(tx, id, op)?
            .ok_or_else(state::recovery_required)
    })
    .unwrap()
}
/// The request a run is made with: the item, and what its consent bound.
pub(in super::super) fn call<S: Subject>(
    s: &S,
    op: OperationId,
    expected: ContextCleanupExpectation,
) -> CleanupContextRequest {
    CleanupContextRequest {
        root: s.root().into(),
        kind: S::KIND,
        operation_id: op,
        item_id: s.id(),
        expected,
    }
}
/// A run, stopped by `token` and telling nobody of its steps.
pub(in super::super) fn run_with<S: Subject>(
    s: &S,
    op: OperationId,
    expected: ContextCleanupExpectation,
    token: &CancellationToken,
) -> Result<ContextCleanupResult, ContextCleanupError> {
    s.service().cleanup_context_observed(
        call(s, op, expected),
        &mut SessionCredentials::new(super::run_tests::NoCredentials),
        CancellationProbe::new(token.clone(), RequestId::new()),
        &mut Unobserved,
    )
}
pub(in super::super) fn run<S: Subject>(
    s: &S,
    op: OperationId,
    expected: ContextCleanupExpectation,
) -> Result<ContextCleanupResult, ContextCleanupError> {
    run_with(s, op, expected, &CancellationToken::new())
}
fn paths<S: Subject>(s: &S) -> [bool; 2] {
    [
        s.repo().refname_to_id(&context_ref(s)).is_ok(),
        worktree(s).exists(),
    ]
}
/// The item's retirement row, as `retire_context` writes it.
fn retired<S: Subject>(s: &S) -> Option<String> {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        Ok(tx
            .query_row(
                "SELECT retired_oid FROM retired_contexts WHERE repository_id=?1 AND item_id=?2",
                rusqlite::params![id, s.id().to_string()],
                |row| row.get::<_, String>(0),
            )
            .ok())
    })
    .unwrap()
}
fn effects(envelope: &Envelope<PrepareDataDto>) -> Vec<PreviewEffect> {
    envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .unwrap()
        .effects
        .iter()
        .map(|effect| effect.effect)
        .collect()
}
fn names(blockers: &[CleanupBlocker]) -> Vec<&'static str> {
    blockers
        .iter()
        .map(|blocker| match blocker {
            CleanupBlocker::ContextMissing => "context_missing",
            CleanupBlocker::ContextNonconforming => "context_nonconforming",
            CleanupBlocker::ContextDirty => "context_dirty",
            CleanupBlocker::ContextConflicted => "context_conflicted",
            CleanupBlocker::ConflictPending => "conflict_pending",
            CleanupBlocker::LocalOperationPending => "local_operation_pending",
            CleanupBlocker::CommentPublicationPending => "comment_publication_pending",
            CleanupBlocker::PrimaryMissing => "primary_missing",
            CleanupBlocker::PrimaryNotCheckedOut => "primary_not_checked_out",
            CleanupBlocker::PrimaryDirty => "primary_dirty",
            CleanupBlocker::PrimaryConflicted => "primary_conflicted",
            CleanupBlocker::ContextBehindRemote => "context_behind_remote",
            CleanupBlocker::HistoryUnknown => "history_unknown",
            CleanupBlocker::NotDoneOnPrimary => "not_done_on_primary",
        })
        .collect()
}
/// What the prepare answered, as its blockers name it.
fn answered_blockers(envelope: &Envelope<PrepareDataDto>) -> Vec<String> {
    match &envelope.data {
        Some(PrepareDataDto::LifecycleBlocked(data)) => data
            .blockers
            .iter()
            .map(|blocker| blocker.as_str().to_owned())
            .collect(),
        other => panic!("not blocked: {other:?}"),
    }
}

/// A local operation of the item that is not finished: the journal row a
/// stopped save leaves, whose target names the item (C12).
fn local_operation_pending<S: Subject>(s: &S) {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        tx.execute(
            "INSERT INTO operation_records(repository_id,root_path,operation_ulid,action,target,state,observed_at)
             SELECT id,root_path,?1,'save_ticket',?2,'created',0 FROM repositories WHERE id=?3",
            rusqlite::params![
                OperationId::new().to_string(),
                format!(
                    "authoring-context-v1/{}/{}/Edit\0",
                    crate::repository::authoring_kind_segment(&S::KIND),
                    s.id()
                ),
                id
            ],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
}

/// The remote's copy of the branch is unobserved and its history is unknown: no
/// remote-tracking tip, and the poll's flag that the history cannot be told.
fn history_unknown<S: Subject>(s: &S) {
    let tracking = format!(
        "refs/remotes/origin/{}",
        context_ref(s).trim_start_matches("refs/heads/")
    );
    s.repo()
        .find_reference(&tracking)
        .unwrap()
        .delete()
        .unwrap();
    state::with_transaction(s.service(), s.root(), |tx, id| {
        tx.execute(
            "UPDATE remote_polling_state SET history_unknown=1 WHERE repository_id=?1",
            [id],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
}

/// A setup that is recorded and that the local primary does not hold yet (a
/// primary branch that does not exist): `kind` is its first-time or change.
fn pending_setup<S: Subject>(s: &S, kind: SetupKind) {
    let record = SetupRecord {
        setup_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        kind,
        remote_name: "origin".into(),
        primary_branch: "trunk".into(),
        endpoint_digest: [7; 32],
        configuration:
            b"format_version = 2\nprimary_branch = \"trunk\"\npublication_remote = \"origin\"\n"
                .to_vec(),
        base_configuration_oid: (kind == SetupKind::Change)
            .then(|| Oid::from_str(&"1".repeat(40)).unwrap()),
        base_oid: None,
        commit_oid: None,
        published_oid: None,
        request_id: RequestId::new(),
        created_at: 1_700_000_000,
    };
    state::with_transaction(s.service(), s.root(), |tx, id| {
        setup_record::delete(tx, id)?;
        setup_record::insert(tx, id, &record)
    })
    .unwrap();
}

/// How many confirmations the registry holds.
fn confirmations<S: Subject>(s: &S) -> i64 {
    state::with_transaction(s.service(), s.root(), |tx, _| {
        Ok(tx
            .query_row("SELECT count(*) FROM confirmation_records", [], |row| {
                row.get(0)
            })
            .unwrap())
    })
    .unwrap()
}

/// Table rows CC1 to CC9: the prepare's answer, its preview and its effects,
/// every blocker in order, the digest's response to each field it binds, and
/// what a confirm that differs does. `with_remote` makes the subject in a
/// repository with a publication remote whose tracking ref names the branch.
pub(in super::super) fn prepare_outcomes<S: Subject>(
    make: impl Fn() -> S,
    with_remote: impl Fn() -> S,
) {
    // CC1: an ID that is no item. Nothing is recorded.
    {
        let s = make();
        let unknown: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap();
        let answer = s.service().prepare(&mutation(&s, unknown));
        assert_eq!(answer.code, ResultCode::ItemNotFound, "CC1: {answer:?}");
        assert!(answer.data.is_none(), "CC1");
        assert_eq!(records(&s), 0, "CC1");
    }
    // CC2: an item with no active context is blocked, and nothing is recorded.
    {
        let s = make();
        s.merge_into_primary();
        let prune = &mut git2::WorktreePruneOptions::new();
        prune.valid(true).working_tree(true);
        s.repo()
            .find_worktree(&s.id().to_string())
            .unwrap()
            .prune(Some(prune))
            .unwrap();
        s.repo()
            .find_reference(&context_ref(&s))
            .unwrap()
            .delete()
            .unwrap();
        // The index holds the item as the primary has it.
        s.service()
            .refresh_repository(crate::repository::RefreshRepositoryRequest {
                root: s.root().into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        let answer = prepared(&s);
        assert_eq!(answer.code, ResultCode::RecoveryRequired, "CC2: {answer:?}");
        assert_eq!(answered_blockers(&answer), ["context_missing"], "CC2");
        assert_eq!(records(&s), 0, "CC2");
    }
    // CC3: an unfinished record of the item holds the prepare off, naming its
    // holder: no request holds the operation, so its resume does.
    {
        let s = make();
        s.merge_into_primary();
        let op = OperationId::new();
        let preview = ready(&s);
        let begin = preview.begin(crate::canonical::Integration::Direct);
        state::with_transaction(s.service(), s.root(), |tx, id| {
            <S::Lifecycle as CleanupLifecycle>::begin(
                tx,
                id,
                op,
                &s.id(),
                preview.expectation().to_bytes(),
                None,
                &begin,
            )
        })
        .unwrap();
        let answer = prepared(&s);
        assert_eq!(answer.code, ResultCode::RecoveryRequired, "CC3: {answer:?}");
        assert!(answer.data.is_none(), "CC3");
        assert!(
            answer.recovery.iter().any(|action| {
                action.action == RecoveryActionKind::OperationResume
                    && action.operation_id.as_deref() == Some(op.to_string().as_str())
            }),
            "CC3: {answer:?}"
        );
        assert_eq!(records(&s), 1, "CC3");
    }
    // CC4: a recorded setup the local primary does not hold yet refuses the
    // prepare, first-time or a change, with nothing recorded and no consent made.
    for kind in [SetupKind::Enable, SetupKind::Change] {
        let s = make();
        s.merge_into_primary();
        pending_setup(&s, kind);
        let consents = confirmations(&s);
        let answer = prepared(&s);
        assert_eq!(
            answer.code,
            ResultCode::SetupPending,
            "CC4 {kind:?}: {answer:?}"
        );
        assert_eq!(answer.outcome, Outcome::Blocked, "CC4 {kind:?}");
        assert!(answer.data.is_none(), "CC4 {kind:?}");
        assert_eq!(records(&s), 0, "CC4 {kind:?}");
        assert_eq!(confirmations(&s), consents, "CC4 {kind:?}: no consent");
        assert!(
            paths(&s) == [true, true],
            "CC4 {kind:?}: nothing is removed"
        );
    }
    // CC5: the blockers, each in its place, and every one of them. Rows are the
    // setup, and the blockers it gives.
    type Setup<'a, S> = (&'static str, &'a dyn Fn(&S), &'static [&'static str]);
    let dirty_context = |s: &S| {
        let file = worktree(s).join(s.item_file());
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("an unsaved line\n");
        std::fs::write(file, text).unwrap();
    };
    let dirty_primary = |s: &S| {
        std::fs::write(s.root().join("ordinary.txt"), "changed\n").unwrap();
    };
    let primary_elsewhere = |s: &S| {
        let head = s.repo().head().unwrap().peel_to_commit().unwrap();
        s.repo().branch("elsewhere", &head, false).unwrap();
        s.repo().set_head("refs/heads/elsewhere").unwrap();
    };
    let rows: [Setup<'_, S>; 10] = [
        ("not merged", &|_| {}, &["not_done_on_primary"]),
        (
            "context dirty",
            &|s| {
                s.merge_into_primary();
                dirty_context(s);
            },
            &["context_dirty"],
        ),
        (
            "primary dirty",
            &|s| {
                s.merge_into_primary();
                dirty_primary(s);
            },
            &["primary_dirty"],
        ),
        (
            "root off the primary",
            &|s| {
                s.merge_into_primary();
                primary_elsewhere(s);
            },
            &["primary_not_checked_out"],
        ),
        (
            "every blocker in the order of the vocabulary",
            &|s| {
                dirty_context(s);
                dirty_primary(s);
            },
            &["context_dirty", "primary_dirty", "not_done_on_primary"],
        ),
        (
            "primary missing",
            &|s| {
                s.merge_into_primary();
                s.repo()
                    .find_reference("refs/heads/main")
                    .unwrap()
                    .delete()
                    .unwrap();
            },
            &["primary_missing"],
        ),
        (
            "a local operation of the item pending",
            &|s| {
                s.merge_into_primary();
                local_operation_pending(s);
            },
            &["local_operation_pending"],
        ),
        (
            "the remote's history unknown",
            &|s| {
                s.merge_into_primary();
                history_unknown(s);
            },
            &["history_unknown"],
        ),
        (
            "every kind of blocker with the remote, in the order of the vocabulary",
            &|s| {
                dirty_context(s);
                local_operation_pending(s);
                dirty_primary(s);
                history_unknown(s);
            },
            &[
                "context_dirty",
                "local_operation_pending",
                "primary_dirty",
                "history_unknown",
                "not_done_on_primary",
            ],
        ),
        (
            "a context behind the remote's copy",
            &|s| {
                s.merge_into_primary();
                // A tip of the remote's that the context does not hold: beside it.
                let parent = s.repo().find_commit(tip(s)).unwrap().parent(0).unwrap();
                let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
                let beside = s
                    .repo()
                    .commit(
                        None,
                        &sig,
                        &sig,
                        "beside",
                        &parent.tree().unwrap(),
                        &[&parent],
                    )
                    .unwrap();
                s.track(beside);
            },
            &["context_behind_remote"],
        ),
    ];
    for (row, setup, expected) in rows {
        // The remote's rows need a remote, the others none.
        let s = if row.contains("remote") {
            with_remote()
        } else {
            make()
        };
        setup(&s);
        let answer = prepared(&s);
        assert_eq!(
            answered_blockers(&answer),
            expected,
            "CC5 {row}: {answer:?}"
        );
        assert_eq!(
            names(&blockers(&s)),
            expected,
            "CC5 {row}: the domain's blockers"
        );
        assert_eq!(records(&s), 0, "CC5 {row}");
        assert!(paths(&s) == [true, true], "CC5 {row}: nothing is removed");
    }
    // CC5, a ticket the local primary holds still open (the primary is the
    // context's tip, with no closure) is not done on the primary either; a
    // document it holds by its ID is.
    if S::KIND == AuthoringKind::Ticket {
        let s = make();
        let head = tip(&s);
        s.repo()
            .reference("refs/heads/main", head, true, "fixture")
            .unwrap();
        s.repo()
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        let answer = prepared(&s);
        assert_eq!(
            answered_blockers(&answer),
            ["not_done_on_primary"],
            "CC5 open: {answer:?}"
        );
        assert_eq!(
            names(&blockers(&s)),
            ["not_done_on_primary"],
            "CC5 open: the domain's blockers"
        );
        assert_eq!(records(&s), 0, "CC5 open");
    }
    // CC6: the proof cannot be decided. A shallow repository is one; nothing is
    // recorded.
    {
        let s = make();
        s.merge_into_primary();
        let primary = s.repo().refname_to_id("refs/heads/main").unwrap();
        std::fs::write(s.repo().path().join("shallow"), format!("{primary}\n")).unwrap();
        let answer = prepared(&s);
        assert_eq!(answer.code, ResultCode::RecoveryRequired, "CC6: {answer:?}");
        assert!(answer.data.is_none(), "CC6");
        assert_eq!(records(&s), 0, "CC6");
    }
    // CC7: ready. The preview's facts, its effects and what it holds back.
    for squash in [false, true] {
        let s = make();
        if squash {
            s.squash_into_primary();
        } else {
            s.merge_into_primary();
        }
        let answer = prepared(&s);
        assert_eq!(answer.code, ResultCode::Ok, "CC7 {squash}: {answer:?}");
        let preview = answer
            .data
            .as_ref()
            .and_then(PrepareDataDto::preview)
            .unwrap();
        assert_eq!(preview.command, "context cleanup");
        let PreviewDetailsDto::ContextCleanup(details) = &preview.details else {
            panic!("CC7 {squash}: {preview:?}");
        };
        assert_eq!(details.item_id, s.id().to_string());
        assert_eq!(details.primary_branch, "main");
        assert_eq!(details.remote, None);
        assert_eq!(details.context_oid, tip(&s).to_string(), "CC7 {squash}");
        assert_eq!(details.remote_context_oid, None);
        assert_eq!(
            details.primary_oid,
            s.repo()
                .refname_to_id("refs/heads/main")
                .unwrap()
                .to_string()
        );
        assert!(details.unheld.is_empty(), "CC7 {squash}: {details:?}");
        assert_eq!(
            effects(&answer),
            [PreviewEffect::WorktreeRemoved, PreviewEffect::BranchDeleted],
            "CC7 {squash}"
        );
        assert_eq!(records(&s), 0, "CC7 {squash}");
    }
    // CC7 with a remote: the tracking tip is `R`, and the remote's branch is
    // among the effects.
    {
        let s = with_remote();
        s.merge_into_primary();
        let answer = prepared(&s);
        let preview = answer
            .data
            .as_ref()
            .and_then(PrepareDataDto::preview)
            .unwrap();
        let PreviewDetailsDto::ContextCleanup(details) = &preview.details else {
            panic!("CC7 remote: {preview:?}");
        };
        assert_eq!(details.remote.as_deref(), Some("origin"));
        assert!(details.remote_context_oid.is_some(), "CC7 remote");
        assert_eq!(
            effects(&answer),
            [
                PreviewEffect::RemoteBranchDeleted,
                PreviewEffect::WorktreeRemoved,
                PreviewEffect::BranchDeleted
            ],
            "CC7 remote"
        );
    }
    // CC7: what the primary does not hold is listed, by path and change.
    {
        let s = make();
        s.merge_into_primary();
        s.commit_in_context("extra.txt", "extra\n");
        let preview = ready(&s);
        let listed: Vec<(String, u8)> = preview
            .unheld()
            .iter()
            .map(|entry| {
                (
                    String::from_utf8(entry.path.clone()).unwrap(),
                    entry.change as u8,
                )
            })
            .collect();
        assert_eq!(listed, [("extra.txt".to_owned(), 0)], "CC7 unheld");
        let answer = prepared(&s);
        let preview = answer
            .data
            .as_ref()
            .and_then(PrepareDataDto::preview)
            .unwrap();
        let PreviewDetailsDto::ContextCleanup(details) = &preview.details else {
            panic!("CC7 unheld: {preview:?}");
        };
        assert_eq!(details.unheld.len(), 1);
        assert_eq!(details.unheld[0].path, "extra.txt");
        assert_eq!(details.unheld[0].change.as_str(), "added");
    }
    // CC7, R-22 and R-43: the branch observed deleted at an `R` other than `L`
    // that holds a commit the primary lacks. `L`'s own proof passes, and the
    // preview still lists what `R` holds, since the tracking ref's deletion
    // drops this clone's only reference to it.
    {
        let s = with_remote();
        s.merge_into_primary();
        let l = tip(&s);
        let on_l = s.repo().find_commit(l).unwrap();
        let mut tree = s.repo().treebuilder(Some(&on_l.tree().unwrap())).unwrap();
        let blob = s.repo().blob(b"pushed by someone else\n").unwrap();
        tree.insert("pushed.txt", blob, 0o100644).unwrap();
        let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let pushed = s
            .repo()
            .commit(
                None,
                &sig,
                &sig,
                "pushed",
                &s.repo().find_tree(tree.write().unwrap()).unwrap(),
                &[&on_l],
            )
            .unwrap();
        s.track(pushed);
        // Not yet deleted: the remote's copy is ahead of the context.
        assert_eq!(names(&blockers(&s)), ["context_behind_remote"], "CC7 R-43");
        let segment = crate::repository::authoring_kind_segment(&S::KIND);
        state::with_transaction(s.service(), s.root(), |tx, _| {
            // The remote no longer advertises the branch.
            tx.execute(
                "DELETE FROM remote_ref_observations WHERE remote_ref=?1",
                [context_ref(&s)],
            )
            .unwrap();
            tx.execute(
                "INSERT OR REPLACE INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,publication_evidence,state,observed_at,last_advertised_oid)
                 SELECT id,?1,?2,?3,?4,'observed_published','remotely_deleted',0,?5 FROM repositories",
                rusqlite::params![
                    context_ref(&s),
                    format!(
                        "refs/remotes/origin/{}",
                        context_ref(&s).trim_start_matches("refs/heads/")
                    ),
                    segment,
                    s.id().to_string(),
                    pushed.to_string()
                ],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let preview = ready(&s);
        assert_eq!(preview.tracking_context(), Some(pushed), "CC7 R-43");
        let listed: Vec<(String, u8)> = preview
            .unheld()
            .iter()
            .map(|entry| {
                (
                    String::from_utf8(entry.path.clone()).unwrap(),
                    entry.change as u8,
                )
            })
            .collect();
        assert_eq!(
            listed,
            [("pushed.txt".to_owned(), 0)],
            "CC7 R-43: R's entries"
        );
        // The digest binds the list: with `R` held, nothing is listed.
        let with_list = preview.expectation();
        let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let primary = s.repo().head().unwrap().peel_to_commit().unwrap();
        let mut index = s.repo().index().unwrap();
        std::fs::write(s.root().join("pushed.txt"), "pushed by someone else\n").unwrap();
        index.add_path(Path::new("pushed.txt")).unwrap();
        index.write().unwrap();
        let tree = s.repo().find_tree(index.write_tree().unwrap()).unwrap();
        s.repo()
            .commit(Some("HEAD"), &sig, &sig, "holds it", &tree, &[&primary])
            .unwrap();
        let held = ready(&s);
        assert!(held.unheld().is_empty(), "CC7 R-43: the primary holds it");
        assert_ne!(held.expectation(), with_list, "CC7 R-43: bound");
    }
    // CC8: the digest binds the context's tip, the unheld entries, the remote's
    // tip, the remote and its endpoints; not the primary's commit.
    {
        let s = make();
        s.merge_into_primary();
        let before = ready(&s).expectation();
        // The primary moves on, holding everything it held.
        std::fs::write(s.root().join("ordinary.txt"), "moved on\n").unwrap();
        let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let mut index = s.repo().index().unwrap();
        index.add_path(Path::new("ordinary.txt")).unwrap();
        index.write().unwrap();
        let tree = s.repo().find_tree(index.write_tree().unwrap()).unwrap();
        let parent = s.repo().head().unwrap().peel_to_commit().unwrap();
        s.repo()
            .commit(Some("HEAD"), &sig, &sig, "moved on", &tree, &[&parent])
            .unwrap();
        assert_eq!(
            ready(&s).expectation(),
            before,
            "CC8: not the primary's commit"
        );
        // The context's tip, with the entries it holds that the primary does
        // not (none) left as they are: a commit of the same tree.
        let tip_before = tip(&s);
        let same_tree = s.repo().find_commit(tip_before).unwrap();
        let rewritten = s
            .repo()
            .commit(
                None,
                &sig,
                &sig,
                "same tree",
                &same_tree.tree().unwrap(),
                &[&same_tree],
            )
            .unwrap();
        s.repo()
            .reference(&context_ref(&s), rewritten, true, "fixture")
            .unwrap();
        let moved_tip = ready(&s);
        assert!(moved_tip.unheld().is_empty(), "CC8: only the tip moved");
        assert_ne!(moved_tip.expectation(), before, "CC8: the context's tip");
        // The unheld list.
        s.commit_in_context("extra.txt", "one\n");
        let moved = ready(&s).expectation();
        assert_ne!(moved, moved_tip.expectation(), "CC8: the entries");
        // The unheld list, with the context's tip where it is: the primary
        // comes to hold the entry.
        std::fs::write(s.root().join("extra.txt"), "one\n").unwrap();
        let mut index = s.repo().index().unwrap();
        index.add_path(Path::new("extra.txt")).unwrap();
        index.write().unwrap();
        let tree = s.repo().find_tree(index.write_tree().unwrap()).unwrap();
        let parent = s.repo().head().unwrap().peel_to_commit().unwrap();
        s.repo()
            .commit(Some("HEAD"), &sig, &sig, "holds it", &tree, &[&parent])
            .unwrap();
        let held = ready(&s);
        assert!(held.unheld().is_empty(), "CC8: the primary holds the entry");
        assert_ne!(held.expectation(), moved, "CC8: the unheld list");
    }
    {
        let s = with_remote();
        s.merge_into_primary();
        // The remote's tip, with the context's own commit left where it is.
        let parent = s.repo().find_commit(tip(&s)).unwrap().parent_id(0).unwrap();
        s.track(parent);
        let behind = ready(&s).expectation();
        s.track(tip(&s));
        let moved = ready(&s).expectation();
        assert_ne!(moved, behind, "CC8: the remote's tip");
        // The remote's endpoints.
        let mut config = s.repo().config().unwrap();
        config
            .set_str("remote.origin.url", "ssh://another@127.0.0.1:1/other")
            .unwrap();
        assert_ne!(
            ready(&s).expectation(),
            moved,
            "CC8: the remote's endpoints"
        );
    }
    // CC9: a confirm that differs from consent is `external_change`, with
    // nothing recorded or deleted.
    {
        let s = make();
        s.merge_into_primary();
        let consented = ready(&s).expectation();
        s.commit_in_context("extra.txt", "after the preview\n");
        let result = run(&s, OperationId::new(), consented);
        assert!(
            matches!(result, Err(ContextCleanupError::ExternalChange)),
            "CC9: {result:?}"
        );
        assert_eq!(records(&s), 0, "CC9");
        assert!(paths(&s) == [true, true], "CC9: nothing is deleted");
        // A blocker is a difference too.
        let s = make();
        s.merge_into_primary();
        let consented = ready(&s).expectation();
        dirty_context(&s);
        let result = run(&s, OperationId::new(), consented);
        assert!(
            matches!(result, Err(ContextCleanupError::ExternalChange)),
            "CC9 blocker: {result:?}"
        );
        assert_eq!(records(&s), 0, "CC9 blocker");
    }
    // CC17 and CC18: with no publication remote, the cleanup is local alone:
    // the worktree removed and the branch deleted at `L`, the context recorded
    // retired at `L`, and the remote's outcome `none`, from which a replay is
    // answered.
    for squash in [false, true] {
        let s = make();
        if squash {
            s.squash_into_primary();
        } else {
            s.merge_into_primary();
        }
        let preview = ready(&s);
        let l = tip(&s);
        let op = OperationId::new();
        let result = run(&s, op, preview.expectation()).unwrap();
        let ContextCleanupResult::Complete(outcome) = &result else {
            panic!("CC17 {squash}: {result:?}");
        };
        assert_eq!(outcome.operation_id(), op);
        assert_eq!(outcome.remote_branch(), RemoteBranchOutcome::Unneeded);
        assert!(paths(&s) == [false, false], "CC17 {squash}: retired");
        assert_eq!(retired(&s), Some(l.to_string()), "CC17 {squash}");
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::Complete);
        assert_eq!(record.remote_branch(), Some(RemoteBranchOutcome::Unneeded));
        assert_eq!(record.merged_context(), Some(l));
        assert_eq!(record.remote_name(), None);
        // The same request again replays the stored outcome.
        let replayed = run(&s, op, preview.expectation()).unwrap();
        assert_eq!(replayed, result, "CC17 {squash}: replay");
        // The retired item is CC2 on a new prepare, once the index holds the
        // item as the primary has it: blocked, its context missing.
        s.service()
            .refresh_repository(crate::repository::RefreshRepositoryRequest {
                root: s.root().into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        let answer = prepared(&s);
        assert_eq!(
            answer.code,
            ResultCode::RecoveryRequired,
            "CC17 {squash}: {answer:?}"
        );
        assert_eq!(
            answered_blockers(&answer),
            ["context_missing"],
            "CC17 {squash}"
        );
    }
}

/// The runner with no remote, past its begin (R0, R1, R7, R8, R11): what stops
/// it, what it leaves, and that the same request goes on once the cause is
/// gone.
pub(in super::super) fn local_runs<S: Subject>(make: impl Fn() -> S) {
    use ContextCleanupError as E;
    // The same operation for another item or another consent is a mismatch.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        run(&s, op, preview.expectation()).unwrap();
        let other = ContextCleanupExpectation::from_bytes([7; 32]);
        let result = run(&s, op, other);
        assert!(matches!(result, Err(E::OperationMismatch)), "{result:?}");
    }
    // A cancellation before the removal leaves the record at `confirmed`, and
    // the same request, not cancelled, finishes it.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let token = CancellationToken::new();
        token.cancel();
        let result = run_with(&s, op, preview.expectation(), &token);
        assert!(matches!(result, Err(E::Interrupted)), "R8: {result:?}");
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::Confirmed, "R8");
        assert_eq!(record.cleanup(), Some(CleanupCategory::Cancelled), "R8");
        assert!(paths(&s) == [true, true], "R8: nothing is removed");
        let result = run(&s, op, preview.expectation()).unwrap();
        assert!(matches!(result, ContextCleanupResult::Complete(_)), "R8");
        assert_eq!(stored(&s, op).step(), ParentStep::Complete);
        assert_eq!(stored(&s, op).cleanup(), None);
    }
    // R1: a record at `confirmed` meets a difference: it ends refused, with
    // nothing deleted, and answers the refusal again.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let token = CancellationToken::new();
        token.cancel();
        run_with(&s, op, preview.expectation(), &token).unwrap_err();
        s.commit_in_context("extra.txt", "after the stop\n");
        let result = run(&s, op, preview.expectation());
        assert!(matches!(result, Err(E::ExternalChange)), "R1: {result:?}");
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::Abandoned, "R1");
        assert!(paths(&s) == [true, true], "R1: nothing is deleted");
        let again = run(&s, op, preview.expectation());
        assert!(matches!(again, Err(E::ExternalChange)), "R1: {again:?}");
        assert!(paths(&s) == [true, true], "R1: still");
    }
    // R1 with no remote, for what only CC12's two checks find: a lock on the
    // worktree taken after consent (the consent's own observation does not see
    // it) ends the record refused before `worktree_removing` is written, with
    // nothing removed, as the remote path ends it. Such a record could not be
    // abandoned.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let token = CancellationToken::new();
        token.cancel();
        run_with(&s, op, preview.expectation(), &token).unwrap_err();
        s.repo()
            .find_worktree(&s.id().to_string())
            .unwrap()
            .lock(Some("a test"))
            .unwrap();
        let result = run(&s, op, preview.expectation());
        assert!(
            matches!(result, Err(E::ExternalChange)),
            "R1 locked: {result:?}"
        );
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "R1 locked");
        assert!(paths(&s) == [true, true], "R1 locked: nothing is removed");
        let again = run(&s, op, preview.expectation());
        assert!(
            matches!(again, Err(E::ExternalChange)),
            "R1 locked: {again:?}"
        );
    }
    // K-22 at `confirmed`: a registry that now holds a remote is a difference
    // from consent, R1; the same stored plan for a record at `confirmed`.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let token = CancellationToken::new();
        token.cancel();
        run_with(&s, op, preview.expectation(), &token).unwrap_err();
        set_registry_plan(&s, Some("origin"), Some("main"));
        let result = run(&s, op, preview.expectation());
        assert!(
            matches!(result, Err(E::ExternalChange)),
            "K-22 R1: {result:?}"
        );
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "K-22 R1");
        assert!(paths(&s) == [true, true], "K-22 R1: nothing is deleted");
    }
    // R7: the removal stops on what it finds, keeps its record at its step with
    // its category, and the same request goes on once that is gone.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let token = CancellationToken::new();
        token.cancel();
        run_with(&s, op, preview.expectation(), &token).unwrap_err();
        advance_to_worktree_removing(&s, op);
        let file = worktree(&s).join(s.item_file());
        let original = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, format!("{original}an unsaved line\n")).unwrap();
        let result = run(&s, op, preview.expectation());
        assert!(matches!(result, Err(E::RecoveryRequired)), "R7: {result:?}");
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::WorktreeRemoving, "R7");
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::ContextChanged),
            "R7"
        );
        assert_eq!(record.remote_branch(), Some(RemoteBranchOutcome::Unneeded));
        assert!(paths(&s) == [true, true], "R7: nothing is removed");
        std::fs::write(&file, original).unwrap();
        let result = run(&s, op, preview.expectation()).unwrap();
        assert!(matches!(result, ContextCleanupResult::Complete(_)), "R7");
        assert!(paths(&s) == [false, false], "R7: retired");
        assert_eq!(stored(&s, op).cleanup(), None, "R7");
    }
    // R-41, a local synchronization of the context and a cleanup of it, in
    // either order. A synchronization that tries to begin once the record is
    // written is refused, so the run is not stopped and the removal never
    // meets one; and one that began before it holds the run off at its
    // entry, with no record written and nothing removed.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let root = std::fs::canonicalize(s.root()).unwrap();
        let (item, kind) = (s.id(), S::KIND);
        let tried = std::rc::Rc::new(std::cell::RefCell::new(None));
        let seen = tried.clone();
        super::run_tests::HOOKS.with(|hooks| {
            hooks.borrow_mut().insert(
                root.clone(),
                Box::new(move |service, point| {
                    if point != FailurePoint::AfterConfirmed {
                        return;
                    }
                    let repository = service.resolve_repository(&root).unwrap();
                    let observation = service
                        .observe_local_context_sync(&repository, kind, &item)
                        .unwrap();
                    *seen.borrow_mut() = Some(service.begin_local_context_sync(
                        &repository,
                        OperationId::new(),
                        kind,
                        &item,
                        &observation.observation,
                    ));
                }),
            );
        });
        let result = run(&s, op, preview.expectation());
        super::run_tests::HOOKS.with(|hooks| hooks.borrow_mut().clear());
        let attempt = tried.borrow_mut().take().expect("the hook ran");
        let refused = attempt.expect_err("R-41: a synchronization began under the record");
        assert_eq!(refused.code(), ResultCode::RecoveryRequired, "R-41");
        assert!(
            matches!(result, Ok(ContextCleanupResult::Complete(_))),
            "R-41: {result:?}"
        );
        assert!(paths(&s) == [false, false], "R-41: retired");
    }
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let repository = s.service().resolve_repository(s.root()).unwrap();
        let observation = s
            .service()
            .observe_local_context_sync(&repository, S::KIND, &s.id())
            .unwrap();
        s.service()
            .begin_local_context_sync(
                &repository,
                OperationId::new(),
                S::KIND,
                &s.id(),
                &observation.observation,
            )
            .unwrap();
        let op = OperationId::new();
        let result = run(&s, op, preview.expectation());
        assert!(
            matches!(result, Err(E::RecoveryRequired)),
            "R-41: {result:?}"
        );
        assert_eq!(records(&s), 0, "R-41: no record is written");
        assert!(paths(&s) == [true, true], "R-41: nothing is removed");
        assert_eq!(retired(&s), None, "R-41");
        // The synchronization is gone: the same request finishes.
        state::with_transaction(s.service(), s.root(), |tx, _| {
            tx.execute("DELETE FROM local_context_sync_records", [])
                .unwrap();
            tx.execute(
                "DELETE FROM operation_records WHERE action='context_sync_local'",
                [],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let result = run(&s, op, preview.expectation()).unwrap();
        assert!(matches!(result, ContextCleanupResult::Complete(_)), "R-41");
        assert!(paths(&s) == [false, false], "R-41: retired");
    }
    // R11 (K-22): a registry whose remote or primary is not the record's keeps
    // the record at its step, names what it began with, removes nothing, and
    // the same request finishes once it is restored.
    {
        let s = make();
        s.merge_into_primary();
        let preview = ready(&s);
        let op = OperationId::new();
        let token = CancellationToken::new();
        token.cancel();
        run_with(&s, op, preview.expectation(), &token).unwrap_err();
        advance_to_worktree_removing(&s, op);
        set_registry_plan(&s, Some("origin"), Some("main"));
        let result = run(&s, op, preview.expectation());
        match result {
            Err(E::ConfigurationChanged { remote, primary }) => {
                assert_eq!((remote, primary), (None, Some("main".to_owned())), "R11");
            }
            other => panic!("R11: {other:?}"),
        }
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::WorktreeRemoving, "R11");
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::RemoteDeletionConfiguration),
            "R11"
        );
        assert!(paths(&s) == [true, true], "R11: nothing is removed");
        set_registry_plan(&s, None, None);
        let result = run(&s, op, preview.expectation()).unwrap();
        assert!(matches!(result, ContextCleanupResult::Complete(_)), "R11");
        assert!(paths(&s) == [false, false], "R11: retired");
    }
}

/// The registry's remote and primary, as a poll writes them.
fn set_registry_plan<S: Subject>(s: &S, remote: Option<&str>, primary: Option<&str>) {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        tx.execute(
            "UPDATE remote_polling_state SET remote_name=?2, primary_branch=?3 WHERE repository_id=?1",
            rusqlite::params![id, remote, primary],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
}

/// A record left at `worktree_removing`, as the step that writes it leaves one
/// when the removal that follows stops.
fn advance_to_worktree_removing<S: Subject>(s: &S, op: OperationId) {
    let mut record = stored(s, op);
    record.set_step(ParentStep::WorktreeRemoving);
    record.set_remote_branch(RemoteBranchOutcome::Unneeded);
    record.set_cleanup(None);
    state::with_transaction(s.service(), s.root(), |tx, id| {
        <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
    })
    .unwrap();
}

/// An unfinished cleanup record, begun as a run's own begin makes it, with no
/// request yet or one the registry holds for its operation.
fn begun<S: Subject>(s: &S, request: Option<&str>) -> OperationId {
    s.merge_into_primary();
    let preview = ready(s);
    let begin = preview.begin(crate::canonical::Integration::Direct);
    let op = OperationId::new();
    state::with_transaction(s.service(), s.root(), |tx, id| {
        <S::Lifecycle as CleanupLifecycle>::begin(
            tx,
            id,
            op,
            &s.id(),
            preview.expectation().to_bytes(),
            None,
            &begin,
        )?;
        if let Some(request) = request {
            tx.execute_batch(&format!(
                "INSERT INTO request_records
                     (request_ulid, attempt, scope_key, command, target, intent_digest, state, accepted_at)
                 VALUES ('{request}', 1, 'scope', 'context cleanup', 'target', '{}', 'accepted', 1);
                 INSERT INTO request_operations VALUES ('{request}', 0, 'remote', '{op}')",
                "0".repeat(64),
            ))
            .unwrap();
        }
        Ok(())
    })
    .unwrap();
    op
}

/// E-23: `operation list` shows an unfinished cleanup record, with no
/// reservation row, as a `close` of its ticket or a `promote` of its document
/// that its request, whose command is `context cleanup`, holds; and `operation
/// resume` of one no request holds continues it, as the request would.
pub(in super::super) fn listed_and_resumed<S: Subject>(make: impl Fn() -> S) {
    use crate::repository::{OperationAction, OperationNextAction};
    // Listed, with no reservation row: the record's action names its command.
    {
        let s = make();
        let op = begun(&s, Some("01ARZ3NDEKTSV4RRFFQ69G5FAX"));
        let repository = s.service().resolve_repository(s.root()).unwrap();
        let list = s.service().list_operations(&repository).unwrap();
        let rows: Vec<_> = list
            .items
            .iter()
            .filter(|row| row.operation_id.as_deref() == Some(op.to_string().as_str()))
            .collect();
        let [row] = rows[..] else {
            panic!("{list:?}");
        };
        assert_eq!(
            row.action,
            match S::KIND {
                AuthoringKind::Ticket => OperationAction::Close,
                AuthoringKind::Document => OperationAction::Promote,
            }
        );
        assert_eq!(row.state, "confirmed");
        assert_eq!(row.item_id.as_deref(), Some(s.id().to_string().as_str()));
        assert_eq!(row.next_action, Some(OperationNextAction::Resume));
        assert_eq!(row.attribution.command.as_deref(), Some("context cleanup"));
    }
    // Resumed, with no request that holds it.
    {
        let s = make();
        let op = begun(&s, None);
        let request = RequestId::new();
        let resume = || {
            s.service().execute(
                crate::repository::MutationCall {
                    request_id: request,
                    confirmation: None,
                    mutation: Mutation::OperationResume(crate::repository::OperationResumeInput {
                        root: s.root().into(),
                        operation_id: op,
                    }),
                },
                &mut crate::repository::keys::SessionCredentials::new(
                    crate::repository::promotion::run_tests::NoCredentials,
                ),
                &mut crate::repository::NoProgress,
                &CancellationToken::new(),
            )
        };
        let answer = resume();
        assert_eq!(answer.code, ResultCode::Ok, "{answer:?}");
        assert!(
            matches!(&answer.data, Some(MutationDataDto::ContextCleanup(data))
                if data.operation_id == op.to_string()
                    && data.remote_branch == Some(crate::repository::ContextCleanupRemoteBranch::Unneeded)),
            "{answer:?}"
        );
        assert_eq!(stored(&s, op).step(), ParentStep::Complete);
        assert!(paths(&s) == [false, false]);
        // The same request again replays what it stored, as it answered.
        let replayed = resume();
        assert_eq!(replayed.code, ResultCode::Ok, "replay: {replayed:?}");
        assert_eq!(
            serde_json::to_value(&replayed.data).unwrap(),
            serde_json::to_value(&answer.data).unwrap(),
            "replay"
        );
    }
    // R11: a resume that finds the configuration changed names it, and offers
    // the resume first, as every resume does, then a look at the repository.
    {
        let s = make();
        let op = begun(&s, None);
        advance_to_worktree_removing(&s, op);
        set_registry_plan(&s, Some("origin"), Some("main"));
        let answer = s.service().execute(
            crate::repository::MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation: Mutation::OperationResume(crate::repository::OperationResumeInput {
                    root: s.root().into(),
                    operation_id: op,
                }),
            },
            &mut crate::repository::keys::SessionCredentials::new(
                crate::repository::promotion::run_tests::NoCredentials,
            ),
            &mut crate::repository::NoProgress,
            &CancellationToken::new(),
        );
        assert!(
            matches!(&answer.data, Some(MutationDataDto::ContextCleanup(data))
                if data.pending == Some(crate::repository::ContextCleanupPending::ConfigurationChanged)),
            "R11 resume: {answer:?}"
        );
        let way_out: Vec<_> = answer.recovery.iter().map(|action| action.action).collect();
        assert_eq!(
            way_out,
            [
                RecoveryActionKind::OperationResume,
                RecoveryActionKind::RepoInspect
            ],
            "R11 resume: {answer:?}"
        );
    }
    // R11 through the request: the confirm stops at its removal, the
    // configuration changes, and the same request, sent again, is told so: its
    // way out looks at the repository (`repo inspect`), then sends the request
    // again (`request retry`), in that order.
    {
        let s = make();
        s.merge_into_primary();
        let preview = prepared(&s);
        let confirmation = preview
            .data
            .as_ref()
            .and_then(PrepareDataDto::preview)
            .unwrap()
            .confirmation_id
            .clone();
        let request = RequestId::new();
        let confirm = || {
            s.service().execute(
                crate::repository::MutationCall {
                    request_id: request,
                    confirmation: Some(
                        crate::repository::ConfirmationId::parse(&confirmation).unwrap(),
                    ),
                    mutation: mutation(&s, s.id()),
                },
                &mut crate::repository::keys::SessionCredentials::new(
                    crate::repository::promotion::run_tests::NoCredentials,
                ),
                &mut crate::repository::NoProgress,
                &CancellationToken::new(),
            )
        };
        // An unsaved line appears once the record is written, so the removal
        // stops on it with the record at `worktree_removing`.
        let file = worktree(&s).join(s.item_file());
        let original = std::fs::read_to_string(&file).unwrap();
        let unsaved = format!("{original}an unsaved line\n");
        let root = std::fs::canonicalize(s.root()).unwrap();
        super::run_tests::HOOKS.with(|hooks| {
            let file = file.clone();
            hooks.borrow_mut().insert(
                root,
                Box::new(move |_, point| {
                    if point == FailurePoint::DuringWorktreeRemoval {
                        std::fs::write(&file, &unsaved).unwrap();
                    }
                }),
            );
        });
        let stopped = confirm();
        super::run_tests::HOOKS.with(|hooks| hooks.borrow_mut().clear());
        assert_eq!(
            stopped.code,
            ResultCode::RecoveryRequired,
            "R11: {stopped:?}"
        );
        std::fs::write(&file, original).unwrap();
        set_registry_plan(&s, Some("origin"), Some("main"));
        let answer = confirm();
        assert!(
            matches!(&answer.data, Some(MutationDataDto::ContextCleanup(data))
                if data.pending == Some(crate::repository::ContextCleanupPending::ConfigurationChanged)),
            "R11: {answer:?}"
        );
        let way_out: Vec<_> = answer.recovery.iter().map(|action| action.action).collect();
        assert_eq!(
            way_out,
            [
                RecoveryActionKind::RepoInspect,
                RecoveryActionKind::RequestRetry
            ],
            "R11: {answer:?}"
        );
        assert!(paths(&s) == [true, true], "R11: nothing is removed");
    }
}

// --- The remote part of the confirm (Task 9): its tables run over a
// publication remote whose transport `FakeIo` scripts, so no case connects.

type E = ContextCleanupError;

/// A run over the scripted transport `io`, stopped by `token`.
fn run_io<S: Subject>(
    s: &S,
    op: OperationId,
    expected: ContextCleanupExpectation,
    io: &mut FakeIo,
    token: &CancellationToken,
) -> Result<ContextCleanupResult, ContextCleanupError> {
    run_cleanup_lifecycle::<S::Lifecycle>(
        s.service(),
        call(s, op, expected),
        Some(CancellationProbe::new(token.clone(), RequestId::new())),
        io,
        &mut Unobserved,
    )
}

/// The remote's branch is gone and was seen to be: no tracking ref, and the last
/// poll recorded the branch deleted, so the history is known (R-43).
fn observed_deleted<S: Subject>(s: &S) {
    let segment = crate::repository::authoring_kind_segment(&S::KIND);
    let tracking = format!("refs/remotes/origin/manyhands/{segment}/{}", s.id());
    let last = s.repo().refname_to_id(&tracking).unwrap();
    s.repo()
        .find_reference(&tracking)
        .unwrap()
        .delete()
        .unwrap();
    state::with_transaction(s.service(), s.root(), |tx, _| {
        tx.execute(
            "DELETE FROM remote_ref_observations WHERE remote_ref=?1",
            [context_ref(s)],
        )
        .unwrap();
        tx.execute(
            "INSERT OR REPLACE INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,publication_evidence,state,observed_at,last_advertised_oid)
             SELECT id,?1,?2,?3,?4,'observed_published','remotely_deleted',0,?5 FROM repositories",
            rusqlite::params![context_ref(s), tracking, segment, s.id().to_string(), last.to_string()],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
}

/// The confirm of a cleanup through the mutation boundary, with the production
/// transport: for a stop that comes before anything is sent.
fn confirm_call<S: Subject>(
    s: &S,
    request: RequestId,
    confirmation: &str,
    token: &CancellationToken,
) -> Envelope<MutationDataDto> {
    s.service().execute(
        crate::repository::MutationCall {
            request_id: request,
            confirmation: Some(crate::repository::ConfirmationId::parse(confirmation).unwrap()),
            mutation: mutation(s, s.id()),
        },
        &mut SessionCredentials::new(super::run_tests::NoCredentials),
        &mut crate::repository::NoProgress,
        token,
    )
}

/// The consent a prepare of the subject's cleanup gives.
fn confirmation_of<S: Subject>(s: &S) -> String {
    prepared(s)
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .unwrap()
        .confirmation_id
        .clone()
}

/// A retiring poll (`PollOnceRetiring`) after a fetch that advertised only the
/// primary: the item's remote branch, which an earlier fetch saw published at its
/// tracking tip, is gone, and the local primary holds the item. The poll's
/// retirement meets that item as a candidate. Returns the envelope.
fn retiring_poll<S: Subject>(s: &S) -> serde_json::Value {
    use crate::repository::{PollOnceInput, RemoteRefObservation};
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let configuration = s
        .service()
        .observation_configuration(s.root(), &plan)
        .unwrap();
    let tip = tracking(s).expect("a tracking ref");
    state::with_transaction(s.service(), s.root(), |tx, id| {
        state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())?;
        let prior = RemoteRefObservation::from_advertisement(
            &plan,
            plan.context(S::KIND, &s.id()).remote_ref(),
            tip,
            Some(tip),
        )
        .unwrap();
        let generation = state::generation(tx, id)?;
        state::persist_complete_advertisement(tx, id, &plan, generation, &[prior], 1)?;
        Ok(())
    })
    .unwrap();
    let primary = s.repo().refname_to_id("refs/heads/main").unwrap();
    s.repo()
        .reference("refs/remotes/origin/main", primary, true, "fixture fetch")
        .unwrap();
    crate::repository::remote::synthetic_fetch(vec![("refs/heads/main".into(), primary)]);
    serde_json::to_value(s.service().execute(
        crate::repository::MutationCall {
            request_id: RequestId::new(),
            confirmation: None,
            mutation: Mutation::PollOnceRetiring(PollOnceInput {
                root: s.root().into(),
            }),
        },
        &mut SessionCredentials::new(super::run_tests::NoCredentials),
        &mut crate::repository::NoProgress,
        &CancellationToken::new(),
    ))
    .unwrap()
}

/// The retirement candidates a poll stored for the subject's item, each with its
/// refusal.
fn candidate_refusals<S: Subject>(s: &S) -> Vec<Option<String>> {
    state::with_transaction(s.service(), s.root(), |tx, _| {
        let mut query = tx
            .prepare("SELECT candidate FROM poll_retirement_candidates")
            .unwrap();
        let rows = query
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        Ok(rows
            .iter()
            .map(|text| serde_json::from_str::<serde_json::Value>(text).unwrap())
            .filter(|candidate| candidate["item_id"] == s.id().to_string())
            .map(|candidate| candidate["refusal"].as_str().map(str::to_owned))
            .collect())
    })
    .unwrap()
}

/// A subject with a publication remote whose context is one commit ahead of its
/// tracking ref, which the primary holds: `(subject, L, R)`.
fn ahead<S: Subject>(make: &impl Fn() -> S) -> (S, Oid, Oid) {
    let s = make();
    let r = tracking(&s).expect("a remote's tracking ref");
    let l = s.commit_in_context("extra.txt", "extra\n");
    s.merge_into_primary();
    (s, l, r)
}

/// The item's remote-tracking ref.
fn tracking<S: Subject>(s: &S) -> Option<Oid> {
    s.repo()
        .refname_to_id(&format!(
            "refs/remotes/origin/manyhands/{}/{}",
            crate::repository::authoring_kind_segment(&S::KIND),
            s.id()
        ))
        .ok()
}

/// The phase of the registry's row under the cleanup's operation.
fn row_phase<S: Subject>(s: &S, op: OperationId) -> Option<String> {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        Ok(tx
            .query_row(
                "SELECT phase FROM remote_operation_records WHERE repository_id=?1 AND operation_ulid=?2",
                rusqlite::params![id, op.to_string()],
                |row| row.get::<_, String>(0),
            )
            .ok())
    })
    .unwrap()
}

/// Whether the cleanup's row holds the repository's reservation.
fn row_holds<S: Subject>(s: &S, op: OperationId) -> bool {
    matches!(
        row_phase(s, op).as_deref(),
        Some("reserved" | "advertising" | "persisting")
    )
}

/// What a finished run reports of the remote's branch.
fn outcome_of(result: Result<ContextCleanupResult, ContextCleanupError>) -> RemoteBranchOutcome {
    match result {
        Ok(
            ContextCleanupResult::Complete(outcome)
            | ContextCleanupResult::IndexPending(crate::repository::IndexPending {
                authoritative: outcome,
                ..
            }),
        ) => outcome.remote_branch(),
        other => panic!("not complete: {other:?}"),
    }
}

/// Nothing was sent or asked of the remote.
fn silent(io: &FakeIo) -> bool {
    let calls = io.calls.borrow();
    calls.deletes == 0 && calls.sent == 0 && calls.advertisements == 0
}

/// The registry's canonical root, which the run's boundary hooks are keyed by.
fn hook_root<S: Subject>(s: &S) -> std::path::PathBuf {
    std::fs::canonicalize(s.root()).unwrap()
}

fn on_boundary<S: Subject>(s: &S, hook: impl FnMut(&RepositoryService, FailurePoint) + 'static) {
    super::run_tests::HOOKS.with(|hooks| {
        hooks.borrow_mut().insert(hook_root(s), Box::new(hook));
    });
}
fn clear_boundary() {
    super::run_tests::HOOKS.with(|hooks| hooks.borrow_mut().clear());
}

/// A run stopped for good at `confirmed`, before it reserves: its record is
/// begun and nothing else is.
fn stopped_at_confirmed<S: Subject>(s: &S, op: OperationId, expected: ContextCleanupExpectation) {
    let token = CancellationToken::new();
    token.cancel();
    let mut io = FakeIo::default();
    let result = run_io(s, op, expected, &mut io, &token);
    assert!(matches!(result, Err(E::Interrupted)), "{result:?}");
    assert!(silent(&io));
    assert_eq!(stored(s, op).step(), ParentStep::Confirmed);
    assert_eq!(row_phase(s, op), None);
}

/// A run cancelled once it holds its reservation, before anything is sent: its
/// record is at `confirmed` and its row holds the repository.
fn stopped_holding<S: Subject + 'static>(
    s: &S,
    op: OperationId,
    expected: ContextCleanupExpectation,
) {
    let token = CancellationToken::new();
    let at = token.clone();
    on_boundary(s, move |_, point| {
        if point == FailurePoint::BeforeRemoteDeletion {
            at.cancel();
        }
    });
    let mut io = FakeIo::default();
    let result = run_io(s, op, expected, &mut io, &token);
    clear_boundary();
    assert!(matches!(result, Err(E::Interrupted)), "{result:?}");
    assert!(silent(&io));
    assert_eq!(stored(s, op).step(), ParentStep::Confirmed);
    assert!(row_holds(s, op), "{:?}", row_phase(s, op));
}

/// The root checkout, which holds the primary, has an unsaved change: a new
/// blocker, which the consent no longer stands with and which the retirement
/// of the context does not care about.
fn primary_dirties<S: Subject>(s: &S) {
    std::fs::write(s.root().join("ordinary.txt"), "changed\n").unwrap();
}

/// A reservation of another operation holds the repository, as a synchronization
/// that is not working would: no process of this host is at work under it.
fn other_holds<S: Subject>(s: &S, row: ProbeRow) -> OperationId {
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    // The registry holds the endpoints as they are, so a reservation after
    // this one does not fence it by registering them.
    let configuration = s
        .service()
        .observation_configuration(s.root(), &plan)
        .unwrap();
    state::with_transaction(s.service(), s.root(), |tx, id| {
        state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest()).map(drop)
    })
    .unwrap();
    let other = OperationId::new();
    let outcome = match row {
        ProbeRow::Synchronization => s
            .service()
            .reserve_remote_operation(
                s.root(),
                other,
                &RemoteOperationTarget::for_primary_synchronization(&plan),
            )
            .unwrap(),
        ProbeRow::Poll => match s
            .service()
            .reserve_remote_poll(
                s.root(),
                other,
                &RemoteOperationTarget::for_poll(&plan),
                RemoteOperationPriority::Poll,
            )
            .unwrap()
        {
            RemotePollReservationOutcome::Reservation(outcome) => outcome,
            RemotePollReservationOutcome::ConflictPending => panic!("a conflict is pending"),
        },
    };
    assert!(matches!(outcome, RemoteReservationOutcome::Reserved(_)));
    state::with_transaction(s.service(), s.root(), |tx, _| {
        tx.execute(
            "UPDATE remote_operation_records SET host=NULL,pid=NULL WHERE operation_ulid=?1",
            [other.to_string()],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
    other
}
#[derive(Clone, Copy)]
enum ProbeRow {
    Synchronization,
    Poll,
}

/// The other row lets the repository go.
fn other_lets_go<S: Subject>(s: &S, other: OperationId) {
    state::with_transaction(s.service(), s.root(), |tx, _| {
        tx.execute(
            "UPDATE remote_operation_records SET phase='cancelled',outcome='cancelled' WHERE operation_ulid=?1",
            [other.to_string()],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
}

/// Table rows CC10 to CC17, CC19, CC27 and CC31: what the confirm of a cleanup
/// with a publication remote does between its reservation and its retirement,
/// over a transport that `FakeIo` scripts.
pub(in super::super) fn confirm_outcomes<S: Subject + 'static>(make: impl Fn() -> S) {
    // CC13 and CC17: the branch is advertised at `R`: `remote_deleting` is stored
    // before the delete is sent, the delete is guarded by `R` (not `L`), and
    // once it is seen the context is retired at `L` with its tracking ref
    // deleted, and the reservation finishes. A request sent again replays what
    // it stored (CC27) and touches nothing.
    {
        let (s, l, r) = ahead(&make);
        let preview = ready(&s);
        assert_eq!(preview.context_oid(), l, "CC13");
        assert_eq!(preview.tracking_context(), Some(r), "CC13");
        let op = OperationId::new();
        let at_send = std::rc::Rc::new(std::cell::RefCell::new(None));
        let mut io = FakeIo {
            on_send: Some(Box::new({
                let (at_send, root) = (at_send.clone(), s.root().to_owned());
                move |service| {
                    *at_send.borrow_mut() = state::with_transaction(service, &root, |tx, id| {
                        Ok(<S::Lifecycle as CleanupLifecycle>::read_record(tx, id, op)?
                            .map(|record| record.step()))
                    })
                    .unwrap();
                }
            })),
            ..FakeIo::default()
        };
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert_eq!(outcome_of(result), RemoteBranchOutcome::Deleted, "CC13");
        assert_eq!(
            *at_send.borrow(),
            Some(ParentStep::RemoteDeleting),
            "CC13: stored before the send"
        );
        {
            let calls = io.calls.borrow();
            assert_eq!(
                (calls.deletes, calls.sent, calls.advertisements),
                (1, 1, 0),
                "CC13"
            );
            assert_eq!(calls.guards, [r], "CC13: guarded by R, not L");
        }
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::Complete, "CC17");
        assert_eq!(record.remote_branch(), Some(RemoteBranchOutcome::Deleted));
        assert!(paths(&s) == [false, false], "CC17: removed");
        assert_eq!(retired(&s), Some(l.to_string()), "CC17: retired at L");
        assert_eq!(tracking(&s), None, "CC17: the tracking ref");
        assert_eq!(row_phase(&s, op).as_deref(), Some("completed"), "CC17");
        let again = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert_eq!(outcome_of(again), RemoteBranchOutcome::Deleted, "CC27");
        assert_eq!(io.calls.borrow().deletes, 1, "CC27: nothing more is sent");
    }
    // CC14: the branch is not advertised (the forge deleted it since): `absent`,
    // with nothing sent.
    {
        let (s, l, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            tip: Some(None),
            ..FakeIo::default()
        };
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert_eq!(outcome_of(result), RemoteBranchOutcome::Absent, "CC14");
        assert_eq!(io.calls.borrow().sent, 0, "CC14");
        assert_eq!(stored(&s, op).step(), ParentStep::Complete, "CC14");
        assert!(paths(&s) == [false, false], "CC14");
        assert_eq!(retired(&s), Some(l.to_string()), "CC14");
        assert_eq!(row_phase(&s, op).as_deref(), Some("completed"), "CC14");
    }
    // CC15: advertised at another tip before the delete, or `Changed` observed
    // after it: the record ends refused, the reservation ends `cancelled` in the
    // same breath, the context is kept; and the same request answers the same.
    for (case, moved) in [("before the delete", true), ("after it", false)] {
        let (s, _, r) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let other = tip(&s);
        let mut io = if moved {
            FakeIo {
                tip: Some(Some(other)),
                ..FakeIo::default()
            }
        } else {
            FakeIo {
                deletion: Some(crate::repository::transport::DeleteObservation::Changed(
                    other,
                )),
                ..FakeIo::default()
            }
        };
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert!(
            matches!(result, Err(E::ExternalChange)),
            "CC15 {case}: {result:?}"
        );
        assert_eq!(io.calls.borrow().sent, usize::from(!moved), "CC15 {case}");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "CC15 {case}");
        assert_eq!(
            row_phase(&s, op).as_deref(),
            Some("cancelled"),
            "CC15 {case}"
        );
        assert!(
            paths(&s) == [true, true],
            "CC15 {case}: the context is kept"
        );
        assert_eq!(retired(&s), None, "CC15 {case}");
        assert_eq!(tracking(&s), Some(r), "CC15 {case}");
        let again = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert!(
            matches!(again, Err(E::ExternalChange)),
            "CC27 {case}: {again:?}"
        );
        assert_eq!(io.calls.borrow().deletes, 1, "CC27 {case}: nothing is sent");
    }
    // CC19: the delete is not seen (still at `R` after it): `push_rejected`, the
    // record unfinished at `remote_deleting`, its reservation kept; the same
    // request observes and tries again, and finishes (CC21).
    {
        let (s, _, r) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            deletion: Some(crate::repository::transport::DeleteObservation::StillPresent(r)),
            ..FakeIo::default()
        };
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert!(
            matches!(&result, Err(E::Synchronization(error))
                if matches!(**error, crate::repository::SynchronizationError::PushRejected)),
            "CC19: {result:?}"
        );
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::RemoteDeleting, "CC19");
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::RemoteDeletionRejected),
            "CC19"
        );
        assert!(row_holds(&s, op), "CC19: the reservation is kept");
        assert!(paths(&s) == [true, true], "CC19");
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert_eq!(outcome_of(result), RemoteBranchOutcome::Deleted, "CC21");
        assert_eq!(io.calls.borrow().sent, 2, "CC21: it deleted again");
    }
    // CC16: with `R` unset and a publication remote set, only the advertisement,
    // as retirement requires fresh evidence of absence: not advertised is `none`
    // and retires; advertised is CC15.
    for advertised in [false, true] {
        let s = make();
        observed_deleted(&s);
        s.merge_into_primary();
        let preview = ready(&s);
        assert_eq!(preview.tracking_context(), None, "CC16");
        let l = preview.context_oid();
        let op = OperationId::new();
        let mut io = FakeIo {
            advertisement: advertised.then_some(l),
            ..FakeIo::default()
        };
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        {
            let calls = io.calls.borrow();
            assert_eq!((calls.deletes, calls.advertisements), (0, 1), "CC16");
        }
        if advertised {
            assert!(matches!(result, Err(E::ExternalChange)), "CC16: {result:?}");
            assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "CC16");
            assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "CC16");
            assert!(paths(&s) == [true, true], "CC16");
        } else {
            assert_eq!(outcome_of(result), RemoteBranchOutcome::Unneeded, "CC16");
            assert_eq!(stored(&s, op).step(), ParentStep::Complete, "CC16");
            assert!(paths(&s) == [false, false], "CC16");
            assert_eq!(retired(&s), Some(l.to_string()), "CC16");
            assert_eq!(row_phase(&s, op).as_deref(), Some("completed"), "CC16");
        }
    }
    // CC10: a run or re-run of a record at `confirmed` meets a difference from
    // consent: the record ends refused with nothing deleted, and a reservation
    // it held from an earlier stop is taken over and ended in the same breath.
    type Difference<'a, S> = (&'static str, &'a dyn Fn(&S, Oid, Oid));
    let differences: [Difference<'_, S>; 3] = [
        ("a commit made with Git", &|s, _, _| {
            s.commit_in_context("more.txt", "more\n");
        }),
        ("a fetch that moved R", &|s, l, _| s.track(l)),
        ("a new blocker", &|s, _, _| primary_dirties(s)),
    ];
    for (difference, change) in differences {
        for holding in [false, true] {
            let case = format!(
                "{difference}, {}",
                if holding { "holding" } else { "not holding" }
            );
            let (s, l, r) = ahead(&make);
            let preview = ready(&s);
            let op = OperationId::new();
            if holding {
                stopped_holding(&s, op, preview.expectation());
            } else {
                stopped_at_confirmed(&s, op, preview.expectation());
            }
            change(&s, l, r);
            let mut io = FakeIo::default();
            let result = run_io(
                &s,
                op,
                preview.expectation(),
                &mut io,
                &CancellationToken::new(),
            );
            assert!(
                matches!(result, Err(E::ExternalChange)),
                "CC10 {case}: {result:?}"
            );
            assert!(silent(&io), "CC10 {case}: nothing is sent");
            assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "CC10 {case}");
            assert_eq!(
                row_phase(&s, op).as_deref(),
                holding.then_some("cancelled"),
                "CC10 {case}: the row"
            );
            assert!(paths(&s) == [true, true], "CC10 {case}");
            assert_eq!(retired(&s), None, "CC10 {case}");
        }
    }
    // CC11: its reservation is `busy` or `poll_yielding`: that code, the record
    // unfinished at `confirmed`, nothing held, nothing sent; the same request
    // finishes once the repository is free.
    for (case, row) in [
        ("busy", ProbeRow::Synchronization),
        ("poll_yielding", ProbeRow::Poll),
    ] {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let other = other_holds(&s, row);
        let mut io = FakeIo::default();
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        match (row, &result) {
            (ProbeRow::Synchronization, Err(E::Busy)) | (ProbeRow::Poll, Err(E::PollYielding)) => {}
            _ => panic!("CC11 {case}: {result:?}"),
        }
        // Through the binding: that code, naming the holder. The envelope puts
        // the named holder in place of the command's data (`reply.rs`), so the
        // reason the cleanup is unfinished (`pending`) shows only where no
        // holder is named.
        let (bound, _, _) = ahead(&make);
        let held = other_holds(&bound, row);
        let consent = confirmation_of(&bound);
        let answer = confirm_call(
            &bound,
            RequestId::new(),
            &consent,
            &CancellationToken::new(),
        );
        assert_eq!(
            answer.code,
            match row {
                ProbeRow::Synchronization => ResultCode::Busy,
                ProbeRow::Poll => ResultCode::PollYielding,
            },
            "CC11 {case}: {answer:?}"
        );
        match row {
            ProbeRow::Synchronization => assert!(
                matches!(&answer.data, Some(MutationDataDto::Blocked(data))
                    if data.blocker.operation_id == held.to_string()),
                "CC11 {case}: names its holder: {answer:?}"
            ),
            // A yielding answer keeps the command's data.
            ProbeRow::Poll => assert!(
                matches!(&answer.data, Some(MutationDataDto::ContextCleanup(data))
                    if data.pending == Some(crate::repository::ContextCleanupPending::PollYielding)),
                "CC11 {case}: {answer:?}"
            ),
        }
        assert!(silent(&io), "CC11 {case}");
        assert_eq!(stored(&s, op).step(), ParentStep::Confirmed, "CC11 {case}");
        assert_eq!(row_phase(&s, op), None, "CC11 {case}: nothing held");
        other_lets_go(&s, other);
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "CC11 {case}"
        );
    }
    // CC12: after the reservation, before the delete may be sent, the full check
    // against `L` fails (an unsaved line in the worktree): the record ends
    // refused, its reservation ends `cancelled` with it, nothing is deleted.
    {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let file = worktree(&s).join(s.item_file());
        let unsaved = format!(
            "{}an unsaved line\n",
            std::fs::read_to_string(&file).unwrap()
        );
        on_boundary(&s, move |_, point| {
            if point == FailurePoint::BeforeRemoteDeletion {
                std::fs::write(&file, &unsaved).unwrap();
            }
        });
        let mut io = FakeIo::default();
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        clear_boundary();
        assert!(matches!(result, Err(E::ExternalChange)), "CC12: {result:?}");
        assert!(silent(&io), "CC12");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "CC12");
        assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "CC12");
        assert!(paths(&s) == [true, true], "CC12");
    }
    // CC31: an abandon landed before the reservation existed: the run that
    // reserves finds its record terminal, ends its own reservation `cancelled`
    // before any transport, deletes nothing, and answers `external_change`.
    {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let root = hook_root(&s);
        on_boundary(&s, move |service, point| {
            if point == FailurePoint::AfterConfirmed {
                state::with_transaction(service, &root, |tx, id| {
                    let mut record = <S::Lifecycle as CleanupLifecycle>::read_record(tx, id, op)?
                        .ok_or_else(state::recovery_required)?;
                    record.refuse();
                    <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
                })
                .unwrap();
            }
        });
        let mut io = FakeIo::default();
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        clear_boundary();
        assert!(matches!(result, Err(E::ExternalChange)), "CC31: {result:?}");
        assert!(silent(&io), "CC31: before any transport");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "CC31");
        assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "CC31");
        assert!(paths(&s) == [true, true], "CC31");
    }
}

/// A process lost where `crash` says: the unwinding stands for the process
/// that was not there to finish.
fn lost<T>(crash: impl FnOnce() -> T) {
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(crash)).is_err(),
        "the run was to be lost"
    );
}

/// A configuration fence, as a key selection or a key clearing raises it: every
/// row in a reservation phase is interrupted and the generation moves on.
fn fence_by_key<S: Subject>(s: &S) {
    state::with_transaction(s.service(), s.root(), |tx, _| {
        state::invalidate_key_selection(tx)
    })
    .unwrap();
}

/// A configuration fence from an endpoint change of the same remote.
fn fence_by_endpoint<S: Subject>(s: &S) {
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(s.service(), s.root(), |tx, id| {
        state::configure_endpoints(tx, id, &plan, &[9; 32]).map(drop)
    })
    .unwrap();
}

/// An unfinished cleanup record with a publication remote, begun as a run's
/// begin makes it, held by the request `request`.
fn begun_remote<S: Subject>(s: &S, preview: &ContextCleanupPreview, request: &str) -> OperationId {
    let begin = preview.begin(crate::canonical::Integration::Direct);
    let op = OperationId::new();
    state::with_transaction(s.service(), s.root(), |tx, id| {
        <S::Lifecycle as CleanupLifecycle>::begin(
            tx,
            id,
            op,
            &s.id(),
            preview.expectation().to_bytes(),
            preview.publication_remote(),
            &begin,
        )?;
        tx.execute_batch(&format!(
            "INSERT INTO request_records
                 (request_ulid, attempt, scope_key, command, target, intent_digest, state, accepted_at)
             VALUES ('{request}', 1, '{}', 'context cleanup', 'target', '{}', 'accepted', 1);
             INSERT INTO request_operations VALUES ('{request}', 0, 'remote', '{op}')",
            hook_root(s).to_str().unwrap(),
            "0".repeat(64),
        ))
        .unwrap();
        Ok(())
    })
    .unwrap();
    op
}

/// Table rows CC20 to CC23, CC25 and CC30, with K-22 and (a0): what a stop
/// after the reservation leaves, what the same request does from it, a process
/// lost at each of the runner's safe points, a configuration fence before and
/// after the delete was observed, and the stop of a request asked to cancel.
pub(in super::super) fn stops_and_crashes<S: Subject + 'static>(make: impl Fn() -> S) {
    use crate::repository::transport::SshTransportErrorKind as Kind;
    let expectation = |s: &S| ready(s).expectation();
    // CC20: a transport, key or host stop after the reservation answers as `item
    // sync` answers it, with the category of the stop, the record unfinished at
    // its step (`remote_deleting` once it was stored), the reservation kept; the
    // same request continues, with no consent check once the delete may have
    // been sent (CC21).
    for (case, kind, category) in [
        (
            "transport",
            Kind::TransportUnavailable,
            CleanupCategory::RemoteDeletionTransport,
        ),
        (
            "key",
            Kind::NoSelectedKey,
            CleanupCategory::RemoteDeletionKey,
        ),
        (
            "unlock",
            Kind::UnlockFailed,
            CleanupCategory::RemoteDeletionUnlock,
        ),
        (
            "host",
            Kind::HostTrustChanged,
            CleanupCategory::RemoteDeletionHost,
        ),
    ] {
        let (s, _, _) = ahead(&make);
        let expected = expectation(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            delete_error: Some(super::run_tests::transport_error(kind)),
            ..FakeIo::default()
        };
        let result = run_io(&s, op, expected, &mut io, &CancellationToken::new());
        assert!(
            matches!(result, Err(E::Synchronization(_))),
            "CC20 {case}: {result:?}"
        );
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::RemoteDeleting, "CC20 {case}");
        assert_eq!(record.cleanup(), Some(category), "CC20 {case}");
        assert!(row_holds(&s, op), "CC20 {case}: kept");
        assert!(paths(&s) == [true, true], "CC20 {case}");
        // The consent no longer stands, and the same request goes on: a delete
        // that may have been sent is not asked for consent again (CC21).
        primary_dirties(&s);
        let result = run_io(&s, op, expected, &mut io, &CancellationToken::new());
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "CC21 {case}"
        );
        assert_eq!(
            io.calls.borrow().sent,
            2,
            "CC21 {case}: it sends again, at R"
        );
    }
    // CC20 before the delete: the advertisement of a cleanup with no tip fails.
    {
        let s = make();
        observed_deleted(&s);
        s.merge_into_primary();
        let expected = expectation(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            advertise_error: Some(super::run_tests::transport_error(
                Kind::TransportUnavailable,
            )),
            ..FakeIo::default()
        };
        let result = run_io(&s, op, expected, &mut io, &CancellationToken::new());
        assert!(
            matches!(result, Err(E::Synchronization(_))),
            "CC20: {result:?}"
        );
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::Confirmed, "CC20");
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::RemoteDeletionTransport),
            "CC20"
        );
        assert!(row_holds(&s, op), "CC20: kept");
        let result = run_io(&s, op, expected, &mut io, &CancellationToken::new());
        assert_eq!(outcome_of(result), RemoteBranchOutcome::Unneeded, "CC20");
    }
    // CC21: a re-run of a record at `remote_deleting` observes: not advertised
    // is `deleted` (K-20); advertised at another tip is CC15.
    for (case, tip, expected) in [
        ("gone", None, true),
        ("moved", Some(Oid::from_bytes(&[7; 20]).unwrap()), false),
    ] {
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            delete_error: Some(super::run_tests::transport_error(
                Kind::TransportUnavailable,
            )),
            ..FakeIo::default()
        };
        run_io(&s, op, consent, &mut io, &CancellationToken::new()).unwrap_err();
        io.tip = Some(tip);
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        if expected {
            assert_eq!(
                outcome_of(result),
                RemoteBranchOutcome::Deleted,
                "CC21 {case}"
            );
            assert_eq!(io.calls.borrow().sent, 1, "CC21 {case}: not sent again");
        } else {
            assert!(
                matches!(result, Err(E::ExternalChange)),
                "CC21 {case}: {result:?}"
            );
            assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "CC21 {case}");
            assert_eq!(
                row_phase(&s, op).as_deref(),
                Some("cancelled"),
                "CC21 {case}"
            );
        }
    }
    // CC22 and the runner's safe points: a process lost at each, and the same
    // request finishes with the outcome it owes. Past the delete it needs no
    // connection; at `remote_deleting` it observes, and a delete that took is
    // `deleted` where one that did not is sent again.
    type Lost = (
        &'static str,
        Option<FailurePoint>,
        ParentStep,
        bool,
        Option<Option<Oid>>,
    );
    let rows: [Lost; 9] = [
        (
            "after confirmed",
            Some(FailurePoint::AfterConfirmed),
            ParentStep::Confirmed,
            false,
            None,
        ),
        (
            "holding, before the delete",
            Some(FailurePoint::BeforeRemoteDeletion),
            ParentStep::Confirmed,
            false,
            None,
        ),
        (
            "after the send, the branch gone",
            None,
            ParentStep::RemoteDeleting,
            false,
            Some(None),
        ),
        (
            "after the send, the branch there",
            None,
            ParentStep::RemoteDeleting,
            false,
            None,
        ),
        (
            "after the delete",
            Some(FailurePoint::AfterRemoteDeletion),
            ParentStep::RemoteDeleted,
            true,
            None,
        ),
        (
            "removing the worktree",
            Some(FailurePoint::DuringWorktreeRemoval),
            ParentStep::WorktreeRemoving,
            true,
            None,
        ),
        (
            "before the branch",
            Some(FailurePoint::BeforeBranchDeletion),
            ParentStep::WorktreeRemoved,
            true,
            None,
        ),
        (
            "before the completion",
            Some(FailurePoint::BeforeCompletion),
            ParentStep::BranchDeleted,
            true,
            None,
        ),
        (
            "after the completion commit",
            Some(FailurePoint::PromotionAfterCompletionCommit),
            ParentStep::Complete,
            true,
            None,
        ),
    ];
    for (case, point, step, silent_after, tip) in rows {
        let (s, l, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let mut io = FakeIo::default();
        match point {
            Some(point) => on_boundary(&s, move |_, at| {
                if at == point {
                    panic!("the process is lost");
                }
            }),
            None => io.on_send = Some(Box::new(|_| panic!("the process is lost"))),
        }
        lost(|| {
            let _ = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        });
        clear_boundary();
        assert_eq!(stored(&s, op).step(), step, "CC22 {case}");
        let mut again = FakeIo {
            tip,
            ..FakeIo::default()
        };
        let result = run_io(&s, op, consent, &mut again, &CancellationToken::new());
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "CC22 {case}"
        );
        assert_eq!(silent(&again), silent_after, "CC22 {case}: the connection");
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::Complete, "CC22 {case}");
        assert!(paths(&s) == [false, false], "CC22 {case}");
        assert_eq!(retired(&s), Some(l.to_string()), "CC22 {case}");
        assert_eq!(tracking(&s), None, "CC22 {case}");
        assert_eq!(
            row_phase(&s, op).as_deref(),
            Some("completed"),
            "CC22 {case}"
        );
    }
    // CC23: after the delete the local removal stops (an unsaved line): the
    // record is unfinished at its step, `recovery_required`, the reservation
    // kept; the same request finishes once the cause is gone, with no
    // connection.
    {
        let (s, l, r) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let file = worktree(&s).join(s.item_file());
        let original = std::fs::read_to_string(&file).unwrap();
        let unsaved = format!("{original}an unsaved line\n");
        let at = file.clone();
        on_boundary(&s, move |_, point| {
            if point == FailurePoint::AfterRemoteDeletion {
                std::fs::write(&at, &unsaved).unwrap();
            }
        });
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        clear_boundary();
        assert!(
            matches!(result, Err(E::RecoveryRequired)),
            "CC23: {result:?}"
        );
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::WorktreeRemoving, "CC23");
        assert_eq!(
            record.remote_branch(),
            Some(RemoteBranchOutcome::Deleted),
            "CC23"
        );
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::ContextChanged),
            "CC23"
        );
        assert!(row_holds(&s, op), "CC23: kept");
        assert!(paths(&s) == [true, true], "CC23");
        assert_eq!(retired(&s), None, "CC23");
        assert_eq!(tracking(&s), Some(r), "CC23");
        std::fs::write(&file, original).unwrap();
        let mut again = FakeIo::default();
        let result = run_io(&s, op, consent, &mut again, &CancellationToken::new());
        assert_eq!(outcome_of(result), RemoteBranchOutcome::Deleted, "CC23");
        assert!(silent(&again), "CC23: no connection");
        assert_eq!(retired(&s), Some(l.to_string()), "CC23");
    }
    // CC23: a branch that moved after the consent, once the delete may have been
    // sent, is not retired at its live tip: the removal is against `L`, stops,
    // and keeps the context as it is.
    {
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            delete_error: Some(super::run_tests::transport_error(
                Kind::TransportUnavailable,
            )),
            ..FakeIo::default()
        };
        run_io(&s, op, consent, &mut io, &CancellationToken::new()).unwrap_err();
        let moved = s.commit_in_context("moved.txt", "moved\n");
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        assert!(
            matches!(result, Err(E::RecoveryRequired)),
            "CC23 moved: {result:?}"
        );
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::WorktreeRemoving, "CC23 moved");
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::ContextChanged),
            "CC23 moved"
        );
        assert_eq!(tip(&s), moved, "CC23 moved: the branch is kept");
        assert!(paths(&s) == [true, true], "CC23 moved");
        assert_eq!(retired(&s), None, "CC23 moved");
    }
    // CC25: `request cancel` before `remote_deleting` is stored: `cancelled`,
    // nothing deleted, the record unfinished with its reservation kept, and the
    // same request continues. Once it is stored the cleanup stops after the
    // delete and the re-run observes it (K-20). The request's flag reaches the
    // cleanup's record through its parent.
    for after_send in [false, true] {
        let case = if after_send {
            "after the send"
        } else {
            "before it"
        };
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let request = "01ARZ3NDEKTSV4RRFFQ69G5FAX";
        let op = begun_remote(&s, &preview, request);
        let cancel = move |service: &RepositoryService| {
            service
                .cancel_request(RequestId::parse(request).unwrap())
                .data
                .expect("the request is asked to stop");
        };
        let mut io = FakeIo::default();
        if after_send {
            io.on_send = Some(Box::new(cancel));
        } else {
            on_boundary(&s, move |service, point| {
                if point == FailurePoint::BeforeRemoteDeletion {
                    cancel(service);
                }
            });
        }
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        clear_boundary();
        assert!(
            matches!(result, Err(E::Interrupted)),
            "CC25 {case}: {result:?}"
        );
        let record = stored(&s, op);
        assert!(
            record.cancel_requested(),
            "CC25 {case}: the request reached the record"
        );
        assert_eq!(
            record.step(),
            if after_send {
                ParentStep::RemoteDeleting
            } else {
                ParentStep::Confirmed
            },
            "CC25 {case}"
        );
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::Cancelled),
            "CC25 {case}"
        );
        assert_eq!(
            io.calls.borrow().sent,
            usize::from(after_send),
            "CC25 {case}"
        );
        assert!(row_holds(&s, op), "CC25 {case}: kept");
        assert!(paths(&s) == [true, true], "CC25 {case}");
        let mut again = FakeIo {
            tip: after_send.then_some(None),
            ..FakeIo::default()
        };
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut again,
            &CancellationToken::new(),
        );
        assert!(result.is_ok(), "CC25 {case}: {result:?}");
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "CC25 {case}"
        );
        assert_eq!(
            again.calls.borrow().sent,
            usize::from(!after_send),
            "CC25 {case}"
        );
    }
    // CC30: a configuration fence interrupts the reservation. Before the
    // delete was observed the same request answers `recovery_required`, naming
    // the operation to abandon, and sends nothing; at `remote_deleted` or later it
    // finishes the local retirement with no connection and ends the fenced
    // row with the record.
    type Fence<S> = (&'static str, fn(&S));
    let fences: [Fence<S>; 2] = [
        ("a key", fence_by_key::<S>),
        ("an endpoint", fence_by_endpoint::<S>),
    ];
    for (fence_case, fence) in fences {
        for observed in [false, true] {
            let case = format!(
                "{fence_case}, {}",
                if observed {
                    "after the delete"
                } else {
                    "before it"
                }
            );
            let (s, l, _) = ahead(&make);
            let consent = expectation(&s);
            let op = OperationId::new();
            if observed {
                on_boundary(&s, |_, point| {
                    if point == FailurePoint::AfterRemoteDeletion {
                        panic!("the process is lost");
                    }
                });
                lost(|| {
                    let _ = run_io(
                        &s,
                        op,
                        consent,
                        &mut FakeIo::default(),
                        &CancellationToken::new(),
                    );
                });
                clear_boundary();
            } else {
                stopped_holding(&s, op, consent);
            }
            fence(&s);
            let mut io = FakeIo::default();
            let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
            assert!(silent(&io), "CC30 {case}: no connection");
            if observed {
                assert_eq!(
                    outcome_of(result),
                    RemoteBranchOutcome::Deleted,
                    "CC30 {case}"
                );
                assert_eq!(stored(&s, op).step(), ParentStep::Complete, "CC30 {case}");
                assert_eq!(
                    row_phase(&s, op).as_deref(),
                    Some("cancelled"),
                    "CC30 {case}"
                );
                assert_eq!(retired(&s), Some(l.to_string()), "CC30 {case}");
                assert!(paths(&s) == [false, false], "CC30 {case}");
            } else {
                assert!(
                    matches!(&result, Err(E::Fenced(fenced)) if *fenced == op),
                    "CC30 {case}: {result:?}"
                );
                assert_eq!(stored(&s, op).step(), ParentStep::Confirmed, "CC30 {case}");
                assert_eq!(
                    row_phase(&s, op).as_deref(),
                    Some("interrupted"),
                    "CC30 {case}"
                );
                assert!(paths(&s) == [true, true], "CC30 {case}");
            }
        }
    }
    // CC30 and checkpoint §3's endpoint rule: the publication remote's URL is
    // changed by hand, with no poll between, while the cleanup holds its row.
    // At `remote_deleting` the re-run takes the row over, finds the live
    // endpoints are not the consented ones, fences itself (the row ends
    // `interrupted`) and answers `Fenced`, sending nothing. At `confirmed` it
    // is a difference from consent: refused, the row `cancelled`.
    for at_remote_deleting in [true, false] {
        let case = if at_remote_deleting {
            "remote_deleting"
        } else {
            "confirmed"
        };
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        if at_remote_deleting {
            let mut io = FakeIo {
                delete_error: Some(super::run_tests::transport_error(
                    Kind::TransportUnavailable,
                )),
                ..FakeIo::default()
            };
            run_io(&s, op, consent, &mut io, &CancellationToken::new()).unwrap_err();
            assert_eq!(
                stored(&s, op).step(),
                ParentStep::RemoteDeleting,
                "URL {case}"
            );
        } else {
            stopped_holding(&s, op, consent);
        }
        s.repo()
            .remote_set_url("origin", "ssh://fixture@127.0.0.1:1/another-repository")
            .unwrap();
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        assert!(silent(&io), "URL {case}: nothing is sent");
        if at_remote_deleting {
            assert!(
                matches!(&result, Err(E::Fenced(fenced)) if *fenced == op),
                "URL {case}: {result:?}"
            );
            assert_eq!(
                stored(&s, op).step(),
                ParentStep::RemoteDeleting,
                "URL {case}"
            );
            assert_eq!(
                row_phase(&s, op).as_deref(),
                Some("interrupted"),
                "URL {case}"
            );
        } else {
            assert!(
                matches!(result, Err(E::ExternalChange)),
                "URL {case}: {result:?}"
            );
            assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "URL {case}");
            assert_eq!(
                row_phase(&s, op).as_deref(),
                Some("cancelled"),
                "URL {case}"
            );
        }
        assert!(paths(&s) == [true, true], "URL {case}");
    }
    // CC30 between runs, on a record at `remote_deleting`: a fence after its stop
    // (a key selection) answers `Fenced`, naming the operation to abandon, and
    // sends nothing.
    {
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let mut io = FakeIo {
            delete_error: Some(super::run_tests::transport_error(
                Kind::TransportUnavailable,
            )),
            ..FakeIo::default()
        };
        run_io(&s, op, consent, &mut io, &CancellationToken::new()).unwrap_err();
        fence_by_key(&s);
        let mut again = FakeIo::default();
        let result = run_io(&s, op, consent, &mut again, &CancellationToken::new());
        assert!(
            matches!(&result, Err(E::Fenced(fenced)) if *fenced == op),
            "CC30 remote_deleting: {result:?}"
        );
        assert!(silent(&again), "CC30 remote_deleting");
        assert_eq!(
            stored(&s, op).step(),
            ParentStep::RemoteDeleting,
            "CC30 remote_deleting"
        );
        assert_eq!(
            row_phase(&s, op).as_deref(),
            Some("interrupted"),
            "CC30 remote_deleting"
        );
    }
    // CC30 during the delete: a fence lands while it is sent, and the delete
    // then fails (the boundary refuses a row that is no longer the run's). The
    // error is read against the row, which says it was fenced.
    {
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let root = hook_root(&s);
        let mut io = FakeIo {
            delete_error: Some(super::run_tests::transport_error(
                Kind::TransportUnavailable,
            )),
            on_send: Some(Box::new(move |service| {
                state::with_transaction(service, &root, |tx, _| {
                    state::invalidate_key_selection(tx)
                })
                .unwrap();
            })),
            ..FakeIo::default()
        };
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        assert!(
            matches!(&result, Err(E::Fenced(fenced)) if *fenced == op),
            "CC30 in the delete: {result:?}"
        );
        assert_eq!(
            stored(&s, op).step(),
            ParentStep::RemoteDeleting,
            "CC30 in the delete"
        );
        assert_eq!(
            row_phase(&s, op).as_deref(),
            Some("interrupted"),
            "CC30 in the delete"
        );
    }
    // R-40, checkpoint §2.2(c): an abandon lands before the reservation, and the
    // safe point right after it then refuses (the row is born asked to stop): the
    // self-check came first, so the record's end took the row with it, and no row
    // is left in a reservation phase under a record that ended.
    {
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let root = hook_root(&s);
        on_boundary(&s, move |service, point| {
            if point == FailurePoint::AfterConfirmed {
                state::with_transaction(service, &root, |tx, id| {
                    let mut record = <S::Lifecycle as CleanupLifecycle>::read_record(tx, id, op)?
                        .ok_or_else(state::recovery_required)?;
                    record.refuse();
                    <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)?;
                    tx.execute_batch(&format!(
                        "CREATE TRIGGER cleanup_row_asked_to_stop AFTER INSERT ON remote_operation_records
                         WHEN NEW.operation_ulid='{op}'
                         BEGIN UPDATE remote_operation_records SET cancel_requested=1 WHERE id=NEW.id; END"
                    ))
                    .unwrap();
                    Ok(())
                })
                .unwrap();
            }
        });
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        clear_boundary();
        assert!(matches!(result, Err(E::ExternalChange)), "R-40: {result:?}");
        assert!(silent(&io), "R-40");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "R-40");
        assert_eq!(
            row_phase(&s, op).as_deref(),
            Some("cancelled"),
            "R-40: no row in a reservation phase"
        );
    }
    // CC30 inside the retirement: a fence that lands while it runs switches the
    // same call to the fenced completion, which ends the row with the record.
    for point in [
        FailurePoint::BeforeBranchDeletion,
        FailurePoint::BeforeCompletion,
    ] {
        let (s, l, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let root = hook_root(&s);
        on_boundary(&s, move |service, at| {
            if at == point {
                state::with_transaction(service, &root, |tx, _| {
                    state::invalidate_key_selection(tx)
                })
                .unwrap();
            }
        });
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        clear_boundary();
        assert!(result.is_ok(), "CC30 {point:?}: {result:?}");
        assert_eq!(
            stored(&s, op).step(),
            ParentStep::Complete,
            "CC30 {point:?}"
        );
        assert_eq!(
            row_phase(&s, op).as_deref(),
            Some("cancelled"),
            "CC30 {point:?}"
        );
        assert_eq!(retired(&s), Some(l.to_string()), "CC30 {point:?}");
    }
    // A commit whose result is lost, past a fence: the record says it finished,
    // and the fenced row it ended is read as ended.
    {
        let (s, l, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        on_boundary(&s, |_, point| {
            if point == FailurePoint::AfterRemoteDeletion {
                panic!("the process is lost");
            }
        });
        lost(|| {
            let _ = run_io(
                &s,
                op,
                consent,
                &mut FakeIo::default(),
                &CancellationToken::new(),
            );
        });
        clear_boundary();
        fence_by_key(&s);
        super::run_tests::COMMIT_HOOKS.with(|hooks| {
            hooks.borrow_mut().insert(hook_root(&s), Box::new(|_| {}));
        });
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "reconcile"
        );
        assert!(silent(&io), "reconcile");
        assert_eq!(stored(&s, op).step(), ParentStep::Complete, "reconcile");
        assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "reconcile");
        assert_eq!(retired(&s), Some(l.to_string()), "reconcile");
    }
    // K-22 with a remote: a registry whose remote or primary is not the record's
    // keeps it at its step once the delete was observed, names what it began
    // with, removes nothing, and the same request finishes once it is restored.
    {
        let (s, l, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        on_boundary(&s, |_, point| {
            if point == FailurePoint::AfterRemoteDeletion {
                panic!("the process is lost");
            }
        });
        lost(|| {
            let _ = run_io(
                &s,
                op,
                consent,
                &mut FakeIo::default(),
                &CancellationToken::new(),
            );
        });
        clear_boundary();
        fence_by_key(&s);
        set_registry_plan(&s, Some("origin"), Some("trunk"));
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        match result {
            Err(E::ConfigurationChanged { remote, primary }) => {
                assert_eq!(
                    (remote.as_deref(), primary.as_deref()),
                    (Some("origin"), Some("main")),
                    "K-22"
                );
            }
            other => panic!("K-22: {other:?}"),
        }
        let record = stored(&s, op);
        assert_eq!(record.step(), ParentStep::RemoteDeleted, "K-22");
        assert_eq!(
            record.cleanup(),
            Some(CleanupCategory::RemoteDeletionConfiguration),
            "K-22"
        );
        assert!(paths(&s) == [true, true], "K-22: nothing is removed");
        assert!(silent(&io), "K-22");
        set_registry_plan(&s, Some("origin"), Some("main"));
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        assert_eq!(outcome_of(result), RemoteBranchOutcome::Deleted, "K-22");
        assert_eq!(retired(&s), Some(l.to_string()), "K-22");
    }
    // K-22, inside the transaction that retires: a plan that changes after the
    // check at the start, before the completion, retires nothing.
    {
        let (s, l, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        let root = hook_root(&s);
        on_boundary(&s, move |service, point| {
            if point == FailurePoint::BeforeCompletion {
                state::with_transaction(service, &root, |tx, id| {
                    tx.execute(
                        "UPDATE remote_polling_state SET primary_branch='trunk' WHERE repository_id=?1",
                        [id],
                    )
                    .unwrap();
                    Ok(())
                })
                .unwrap();
            }
        });
        let mut io = FakeIo::default();
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        clear_boundary();
        assert!(
            matches!(result, Err(E::ConfigurationChanged { .. })),
            "K-22 in tx: {result:?}"
        );
        assert_eq!(retired(&s), None, "K-22 in tx: nothing is retired");
        assert_ne!(stored(&s, op).step(), ParentStep::Complete, "K-22 in tx");
        set_registry_plan(&s, Some("origin"), Some("main"));
        let result = run_io(&s, op, consent, &mut io, &CancellationToken::new());
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "K-22 in tx"
        );
        assert_eq!(retired(&s), Some(l.to_string()), "K-22 in tx");
    }
    // The binding's answers to a stop before the delete (R4, R10): a busy
    // reservation names its holder; a fenced one answers `recovery_required`
    // with the operation to abandon after a look at the repository.
    {
        let confirm = confirm_call::<S>;
        let confirmation = confirmation_of::<S>;
        // Busy.
        let (s, _, _) = ahead(&make);
        let other = other_holds(&s, ProbeRow::Synchronization);
        let consent = confirmation(&s);
        let answer = confirm(&s, RequestId::new(), &consent, &CancellationToken::new());
        assert_eq!(answer.code, ResultCode::Busy, "R4: {answer:?}");
        assert!(
            answer.recovery.iter().any(|action| {
                action.action == RecoveryActionKind::OperationShow
                    && action.operation_id.as_deref() == Some(other.to_string().as_str())
            }),
            "R4: names the holder: {answer:?}"
        );
        // Fenced.
        let (s, _, _) = ahead(&make);
        let consent = confirmation(&s);
        let request = RequestId::new();
        let token = CancellationToken::new();
        let at = token.clone();
        on_boundary(&s, move |_, point| {
            if point == FailurePoint::BeforeRemoteDeletion {
                at.cancel();
            }
        });
        let stopped = confirm(&s, request, &consent, &token);
        clear_boundary();
        assert_eq!(stopped.code, ResultCode::Cancelled, "R8: {stopped:?}");
        fence_by_key(&s);
        let answer = confirm(&s, request, &consent, &CancellationToken::new());
        assert_eq!(answer.code, ResultCode::RecoveryRequired, "R10: {answer:?}");
        let Some(MutationDataDto::ContextCleanup(data)) = &answer.data else {
            panic!("R10: {answer:?}");
        };
        let way_out: Vec<_> = answer
            .recovery
            .iter()
            .map(|action| (action.action, action.operation_id.clone()))
            .collect();
        assert_eq!(
            way_out,
            [
                (RecoveryActionKind::RepoInspect, None),
                (
                    RecoveryActionKind::OperationAbandon,
                    Some(data.operation_id.clone())
                )
            ],
            "R10: {answer:?}"
        );
    }
    // (a0): a refused record whose reservation a lost process left in a
    // reservation phase has that row ended when the request is sent again,
    // unless another process of this host works under it.
    for (case, pid) in [
        ("a process that is gone", None),
        ("a live process", Some(super::run_tests::HAND_OFF_LIVE_PID)),
    ] {
        let (s, _, _) = ahead(&make);
        let consent = expectation(&s);
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        state::with_transaction(s.service(), s.root(), |tx, id| {
            let mut record = <S::Lifecycle as CleanupLifecycle>::read_record(tx, id, op)?
                .ok_or_else(state::recovery_required)?;
            record.refuse();
            <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)?;
            if let Some(pid) = pid {
                tx.execute(
                    "UPDATE remote_operation_records SET host=?2,pid=?3 WHERE operation_ulid=?1",
                    rusqlite::params![op.to_string(), crate::repository::this_host(), pid],
                )
                .unwrap();
            }
            Ok(())
        })
        .unwrap();
        // The process table is the hand-off's, never the machine's.
        let mut io = FakeIo::default();
        let result = run_cleanup_lifecycle::<S::Lifecycle>(
            &probing(&s),
            call(&s, op, consent),
            Some(CancellationProbe::new(
                CancellationToken::new(),
                RequestId::new(),
            )),
            &mut io,
            &mut Unobserved,
        );
        assert!(silent(&io), "(a0) {case}");
        match pid {
            None => {
                assert!(
                    matches!(result, Err(E::ExternalChange)),
                    "(a0) {case}: {result:?}"
                );
                assert_eq!(
                    row_phase(&s, op).as_deref(),
                    Some("cancelled"),
                    "(a0) {case}"
                );
            }
            Some(_) => {
                assert!(
                    matches!(&result, Err(E::Repository(error))
                        if error.kind == crate::repository::RepositoryErrorKind::RepositoryBusy
                            && error.blocker().is_some_and(|b| b.operation_id == op)),
                    "(a0) {case}: {result:?}"
                );
                assert!(row_holds(&s, op), "(a0) {case}: left as it is");
            }
        }
    }
}

/// Table rows CC3, CC24, CC28 and CC29: what an unfinished cleanup holds. Its
/// item's close, withdraw or promote prepare is held off (`prepares` gives them
/// for the subject's kind); while its reservation is held every local write of
/// the repository and `index refresh` answer `recovery_required` naming it, and
/// a poll, an `item sync` and a `repo sync` answer `busy`, none republishing the
/// branch or materializing it again; each retirement path refuses its item, and
/// retires it once the record is finished.
pub(in super::super) fn holds_its_item_and_the_repository<S: Subject + 'static>(
    make: impl Fn() -> S,
    prepares: impl Fn(&S) -> Vec<Mutation>,
) {
    use crate::repository::{
        AuthoringTarget, ContextIntent, DocumentDraft, ExpectedPathObservation,
        PollPublicationRemoteRequest, RefreshRepositoryRequest, RemotePollError,
        RemotePollInvocation, RepositoryErrorKind, RetireContextRequest, SaveDocumentRequest,
        SubmitCommentRequest, SynchronizationError, SynchronizationTarget,
        SynchronizeRemoteRequest,
    };
    // CC3 and CC28: its item's close, withdraw or promote prepare is held off, and
    // its retirement is refused, naming its holder, whatever stands of its
    // reservation: none yet, held, or fenced (whose holds lapse, K-21, and these
    // do not).
    for (case, state) in [("no reservation", 0), ("held", 1), ("fenced", 2)] {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        match state {
            0 => stopped_at_confirmed(&s, op, preview.expectation()),
            _ => stopped_holding(&s, op, preview.expectation()),
        }
        if state == 2 {
            fence_by_key(&s);
            assert!(!row_holds(&s, op), "CC28 {case}: the row's holds lapse");
        }
        for mutation in prepares(&s) {
            let answer = s.service().prepare(&mutation);
            assert_eq!(
                answer.code,
                ResultCode::RecoveryRequired,
                "CC3 {case}: {answer:?}"
            );
            assert!(answer.data.is_none(), "CC3 {case}");
            assert!(
                answer.recovery.iter().any(|action| {
                    action.action == RecoveryActionKind::OperationResume
                        && action.operation_id.as_deref() == Some(op.to_string().as_str())
                }),
                "CC3 {case}: {answer:?}"
            );
        }
        let retired_now = s.service().retire_context(RetireContextRequest {
            root: s.root().into(),
            kind: S::KIND,
            item_id: s.id(),
            operation_id: OperationId::new(),
        });
        assert!(
            matches!(&retired_now, Err(error)
                if error.kind == RepositoryErrorKind::RecoveryRequired
                    && error.blocker().is_some_and(|b| b.operation_id == op)),
            "CC28 {case}: {:?}",
            retired_now.as_ref().err()
        );
        assert!(paths(&s) == [true, true], "CC28 {case}");
        assert_eq!(retired(&s), None, "CC28 {case}");
    }
    // CC24: the writers, the poll and the synchronizations meet the cleanup's
    // reservation, which is the run's own (a process that is gone, as a test
    // sees it) and is not let go.
    for (case, stopped_at) in [("confirmed", false), ("remote_deleting", true)] {
        let (s, l, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        if stopped_at {
            let mut io = FakeIo {
                delete_error: Some(super::run_tests::transport_error(
                    crate::repository::transport::SshTransportErrorKind::TransportUnavailable,
                )),
                ..FakeIo::default()
            };
            run_io(
                &s,
                op,
                preview.expectation(),
                &mut io,
                &CancellationToken::new(),
            )
            .unwrap_err();
        } else {
            stopped_holding(&s, op, preview.expectation());
        }
        let after = RepositoryService::open_at(s.service().registry_path.parent().unwrap())
            .unwrap()
            .with_sleeper_for_testing(std::sync::Arc::new(super::run_tests::NoSleep))
            .with_wait_policy_for_testing(super::run_tests::WAIT_POLICY)
            .with_process_probe_for_testing(std::sync::Arc::new(super::run_tests::OnlyTheHandOff));
        let names_it = |error: &crate::repository::RepositoryError| {
            error.kind == RepositoryErrorKind::RecoveryRequired
                && error.blocker().is_some_and(|b| b.operation_id == op)
        };
        let root: std::path::PathBuf = s.root().into();
        let target = |operation_id| AuthoringTarget {
            root: root.clone(),
            kind: AuthoringKind::Document,
            item_id: "01ARZ3NDEKTSV4RRFFQ69G5FB0".parse().unwrap(),
            intent: ContextIntent::Create,
            operation_id,
        };
        let saved = after.save_document(SaveDocumentRequest {
            target: target(OperationId::new()),
            source_path: None,
            destination_path: "docs/another.md".into(),
            draft: DocumentDraft {
                title: "another document".into(),
                body: "another body\n".into(),
            },
            expected_source: None,
            expected_destination: ExpectedPathObservation::Missing,
        });
        assert!(
            matches!(&saved, Err(error) if names_it(error)),
            "CC24 {case}: a save: {:?}",
            saved.as_ref().err()
        );
        let commented = after.checkpoint_comment_locally(
            SubmitCommentRequest {
                target: AuthoringTarget {
                    root: root.clone(),
                    kind: S::KIND,
                    item_id: s.id(),
                    intent: ContextIntent::Edit,
                    operation_id: OperationId::new(),
                },
                comment_id: "01BX5ZZKBKACTAV9WEVGEMMVS0".parse().unwrap(),
                parent_id: None,
                body: "A comment.\n".into(),
                expected_destination: ExpectedPathObservation::Missing,
            },
            None,
        );
        assert!(
            matches!(&commented, Err(error) if names_it(error)),
            "CC24 {case}: a comment: {:?}",
            commented.as_ref().err()
        );
        let refreshed = after.refresh_repository(RefreshRepositoryRequest {
            root: root.clone(),
            operation_id: OperationId::new(),
        });
        assert!(
            matches!(&refreshed, Err(error) if names_it(error)),
            "CC24 {case}: an index refresh: {:?}",
            refreshed.as_ref().err()
        );
        let polled = after.poll_publication_remote(
            PollPublicationRemoteRequest {
                root: root.clone(),
                operation_id: OperationId::new(),
                invocation: RemotePollInvocation::Explicit,
                approval: None,
                restart: false,
            },
            &mut SessionCredentials::new(super::run_tests::NoCredentials),
        );
        assert!(
            matches!(polled, Err(RemotePollError::Busy)),
            "CC24 {case}: a poll: {polled:?}"
        );
        for (what, target) in [
            (
                "an item sync",
                SynchronizationTarget::Context {
                    kind: S::KIND,
                    item_id: s.id(),
                },
            ),
            ("a repo sync", SynchronizationTarget::Primary),
        ] {
            let synchronized = after.synchronize_remote(
                SynchronizeRemoteRequest {
                    root: root.clone(),
                    operation_id: OperationId::new(),
                    target,
                    approval: None,
                    confirmed_identity: None,
                    restart: false,
                },
                &mut SessionCredentials::new(super::run_tests::NoCredentials),
            );
            assert!(
                matches!(synchronized, Err(SynchronizationError::Busy)),
                "CC24 {case}: {what}: {synchronized:?}"
            );
        }
        assert!(
            row_holds(&s, op),
            "CC24 {case}: the reservation is not let go"
        );
        assert_eq!(
            tracking(&s),
            Some(preview.tracking_context().unwrap()),
            "CC24 {case}"
        );
        // CC28: the retirement of its item is refused, naming the holder, at
        // every step.
        let retired_now = after.retire_context(RetireContextRequest {
            root: root.clone(),
            kind: S::KIND,
            item_id: s.id(),
            operation_id: OperationId::new(),
        });
        assert!(
            matches!(&retired_now, Err(error) if names_it(error)),
            "CC28 {case}: {retired_now:?}"
        );
        assert!(paths(&s) == [true, true], "CC28 {case}");
        assert_eq!(retired(&s), None, "CC28 {case}");
        // The same request finishes, and lets the writers go.
        let mut io = FakeIo::default();
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert_eq!(
            outcome_of(result),
            RemoteBranchOutcome::Deleted,
            "CC24 {case}"
        );
        assert_eq!(
            retired(&s),
            Some(l.to_string()),
            "CC28 {case}: retired once"
        );
        assert!(
            after
                .refresh_repository(RefreshRepositoryRequest {
                    root: root.clone(),
                    operation_id: OperationId::new(),
                })
                .is_ok(),
            "CC24 {case}: the refresh goes on"
        );
    }
    // CC28: a refused cleanup holds nothing: the retirement of its item is
    // not refused naming it.
    {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        stopped_at_confirmed(&s, op, preview.expectation());
        primary_dirties(&s);
        let mut io = FakeIo::default();
        let result = run_io(
            &s,
            op,
            preview.expectation(),
            &mut io,
            &CancellationToken::new(),
        );
        assert!(matches!(result, Err(E::ExternalChange)), "CC28: {result:?}");
        let retired_now = s.service().retire_context(RetireContextRequest {
            root: s.root().into(),
            kind: S::KIND,
            item_id: s.id(),
            operation_id: OperationId::new(),
        });
        assert!(
            !matches!(&retired_now, Err(error)
                if error.blocker().is_some_and(|b| b.operation_id == op)),
            "CC28: an abandoned cleanup holds nothing: {retired_now:?}"
        );
    }
    // CC28, `context retire` itself (the verb, which authenticates and claims the
    // branch): refused, naming the holder, with no connection made, at every
    // step the cleanup holds, with no reservation or a fenced one.
    for fenced in [false, true] {
        let case = if fenced { "a fenced row" } else { "no row" };
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        if fenced {
            stopped_holding(&s, op, preview.expectation());
            fence_by_key(&s);
        } else {
            stopped_at_confirmed(&s, op, preview.expectation());
        }
        let answer = s.service().execute(
            crate::repository::MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation: Mutation::ContextRetire(crate::repository::ContextRetireInput {
                    root: s.root().into(),
                    kind: S::KIND,
                    id: s.id(),
                }),
            },
            &mut SessionCredentials::new(super::run_tests::NoCredentials),
            &mut crate::repository::NoProgress,
            &CancellationToken::new(),
        );
        assert_eq!(
            answer.code,
            ResultCode::RecoveryRequired,
            "CC28 verb, {case}: {answer:?}"
        );
        assert!(
            matches!(&answer.data, Some(MutationDataDto::Blocked(data))
                if data.blocker.operation_id == op.to_string()),
            "CC28 verb, {case}: names the holder: {answer:?}"
        );
        assert!(paths(&s) == [true, true], "CC28 verb, {case}");
    }
    // CC28, the poll's retirement: the poll that sees the item's branch gone and
    // its work on the primary leaves a context an unfinished cleanup holds, with
    // no reservation or with a fenced one, whose holds lapse and these do not. The
    // control, with no record, retires; so does the poll after the cleanup ended.
    {
        let (s, _, _) = ahead(&make);
        let value = retiring_poll(&s);
        assert!(paths(&s) == [false, false], "CC28 poll control: {value}");
    }
    for fenced in [false, true] {
        let case = if fenced { "a fenced row" } else { "no row" };
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        if fenced {
            stopped_holding(&s, op, preview.expectation());
            fence_by_key(&s);
        } else {
            stopped_at_confirmed(&s, op, preview.expectation());
        }
        let value = retiring_poll(&s);
        assert!(paths(&s) == [true, true], "CC28 poll, {case}: {value}");
        assert_eq!(retired(&s), None, "CC28 poll, {case}");
        assert_eq!(
            candidate_refusals(&s),
            [Some("recovery_required".to_owned())],
            "CC28 poll, {case}: skipped when captured"
        );
        // The record ends refused, and the next poll retires the context.
        state::with_transaction(s.service(), s.root(), |tx, id| {
            let mut record = <S::Lifecycle as CleanupLifecycle>::read_record(tx, id, op)?
                .ok_or_else(state::recovery_required)?;
            record.refuse();
            <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
        })
        .unwrap();
        let value = retiring_poll(&s);
        assert!(
            paths(&s) == [false, false],
            "CC28 poll, {case}, after: {value}"
        );
    }
    // CC28's backstop, `claim_initial`: a candidate the poll captured before the
    // cleanup began (the capture saw no record) is met by the claim, which refuses
    // it and leaves the context alone. The cleanup begins in the window between
    // the capture and the claim.
    {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        let (root, item) = (hook_root(&s), s.id());
        let began = std::rc::Rc::new(std::cell::Cell::new(false));
        let at = began.clone();
        crate::repository::context_retirement::handoff::observe_eligible(move |service| {
            let begin = preview.begin(crate::canonical::Integration::Direct);
            state::with_transaction(service, &root, |tx, id| {
                <S::Lifecycle as CleanupLifecycle>::begin(
                    tx,
                    id,
                    op,
                    &item,
                    preview.expectation().to_bytes(),
                    preview.publication_remote(),
                    &begin,
                )
            })
            .unwrap();
            at.set(true);
        });
        let value = retiring_poll(&s);
        assert!(began.get(), "CC28 claim: the record never began: {value}");
        assert!(
            paths(&s) == [true, true],
            "CC28 claim: the context was retired: {value}"
        );
        let retirement = &value["data"]["retirements"][0];
        assert_eq!(retirement["state"], "refused", "CC28 claim: {value}");
        assert_eq!(
            retirement["code"], "recovery_required",
            "CC28 claim: {value}"
        );
        assert_eq!(stored(&s, op).step(), ParentStep::Confirmed, "CC28 claim");
    }
    // CC29: a change of a setting while a cleanup is unfinished: a direct
    // `remote remove` is refused while the cleanup's reservation is held.
    {
        let (s, _, _) = ahead(&make);
        let preview = ready(&s);
        let op = OperationId::new();
        stopped_holding(&s, op, preview.expectation());
        let removed = s
            .service()
            .remove_remote(crate::repository::RemoveRemoteRequest {
                root: s.root().into(),
                name: "origin".into(),
                operation_id: OperationId::new(),
            });
        assert!(
            matches!(&removed, Err(error)
                if error.kind == crate::repository::RepositoryErrorKind::RecoveryRequired
                    && error.blocker().is_some_and(|b| b.operation_id == op)),
            "CC29: {:?}",
            removed.as_ref().err()
        );
        assert!(row_holds(&s, op), "CC29");
        assert_eq!(stored(&s, op).step(), ParentStep::Confirmed, "CC29");
    }
}

/// The request, as the registry holds it, that accepted the cleanup's operation:
/// what `operation abandon` finishes.
fn hold<S: Subject>(s: &S, op: OperationId) -> String {
    let request = RequestId::new().to_string();
    state::with_transaction(s.service(), s.root(), |tx, _| {
        tx.execute_batch(&format!(
            "INSERT INTO request_records
                 (request_ulid, attempt, scope_key, command, target, intent_digest, state, accepted_at)
             VALUES ('{request}', 1, '{}', 'context cleanup', 'target', '{}', 'accepted', 1);
             INSERT INTO request_operations VALUES ('{request}', 0, 'remote', '{op}')",
            hook_root(s).to_str().unwrap(),
            "0".repeat(64),
        ))
        .unwrap();
        Ok(())
    })
    .unwrap();
    request
}

/// What the registry stores of the request: its state and the code it was
/// finished with.
fn request_standing<S: Subject>(s: &S, request: &str) -> (String, Option<String>) {
    state::with_transaction(s.service(), s.root(), |tx, _| {
        Ok(tx
            .query_row(
                "SELECT state, code FROM request_records WHERE request_ulid=?1",
                [request],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap())
    })
    .unwrap()
}

/// The owner epoch of the row under the cleanup's operation.
fn row_epoch<S: Subject>(s: &S, op: OperationId) -> Option<i64> {
    state::with_transaction(s.service(), s.root(), |tx, id| {
        Ok(tx
            .query_row(
                "SELECT owner_epoch FROM remote_operation_records WHERE repository_id=?1 AND operation_ulid=?2",
                rusqlite::params![id, op.to_string()],
                |row| row.get::<_, i64>(0),
            )
            .ok())
    })
    .unwrap()
}

fn abandon_of<S: Subject>(s: &S, op: OperationId) -> Mutation {
    Mutation::OperationAbandon(crate::repository::OperationAbandonInput {
        root: s.root().into(),
        operation_id: op,
    })
}

/// The preview of `operation abandon` of `op`, asked of `service`.
fn abandon_prepared<S: Subject>(
    service: &RepositoryService,
    s: &S,
    op: OperationId,
) -> Envelope<PrepareDataDto> {
    service.prepare(&abandon_of(s, op))
}

/// The confirmation and the details of an abandon's preview, which is `ok`.
fn abandon_preview(envelope: &Envelope<PrepareDataDto>) -> (String, serde_json::Value) {
    assert_eq!(envelope.code, ResultCode::Ok, "{envelope:?}");
    let preview = envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .unwrap();
    (
        preview.confirmation_id.clone(),
        serde_json::to_value(preview).unwrap(),
    )
}

/// The confirmed abandon, as a request of its own.
fn abandon_confirmed<S: Subject>(
    service: &RepositoryService,
    s: &S,
    op: OperationId,
    consent: &str,
) -> Envelope<MutationDataDto> {
    service.execute(
        crate::repository::MutationCall {
            request_id: RequestId::new(),
            confirmation: Some(crate::repository::ConfirmationId::parse(consent).unwrap()),
            mutation: abandon_of(s, op),
        },
        &mut SessionCredentials::new(super::run_tests::NoCredentials),
        &mut crate::repository::NoProgress,
        &CancellationToken::new(),
    )
}

/// The action an abandon of a cleanup is shown and answered under.
fn lifecycle_action_name<S: Subject>() -> &'static str {
    match S::KIND {
        AuthoringKind::Ticket => "close",
        AuthoringKind::Document => "promote",
    }
}

/// What `operation list` shows of the cleanup's operation: every entry that
/// names it (a parent's reservation row is never listed beside its record).
fn listed_entries<S: Subject>(s: &S, op: OperationId) -> Vec<crate::repository::OperationDto> {
    let repository = s.service().resolve_repository(s.root()).unwrap();
    s.service()
        .list_operations(&repository)
        .unwrap()
        .items
        .into_iter()
        .filter(|row| row.operation_id.as_deref() == Some(op.to_string().as_str()))
        .collect()
}

/// The registry's process table holds the process `HAND_OFF_LIVE_PID` only, and
/// no other one is at work (the real table is never read).
fn probing<S: Subject>(s: &S) -> RepositoryService {
    RepositoryService::open_at(s.service().registry_path.parent().unwrap())
        .unwrap()
        .with_sleeper_for_testing(std::sync::Arc::new(super::run_tests::NoSleep))
        .with_wait_policy_for_testing(super::run_tests::WAIT_POLICY)
        .with_process_probe_for_testing(std::sync::Arc::new(super::run_tests::OnlyTheHandOff))
}

/// A process of this host at work under the cleanup's row.
fn worked_under<S: Subject>(s: &S, op: OperationId) {
    state::with_transaction(s.service(), s.root(), |tx, _| {
        tx.execute(
            "UPDATE remote_operation_records SET host=?2, pid=?3 WHERE operation_ulid=?1",
            rusqlite::params![
                op.to_string(),
                crate::repository::this_host(),
                super::run_tests::HAND_OFF_LIVE_PID
            ],
        )
        .unwrap();
        Ok(())
    })
    .unwrap();
}

/// What stands of the repository an abandon leaves as it was: the context's ref
/// and worktree, the tracking ref and the retirement.
fn kept<S: Subject>(s: &S) -> ([bool; 2], Option<Oid>, Option<String>) {
    (paths(s), tracking(s), retired(s))
}

/// Table rows CC26 and CC27, with R-36, (a0) and R10: `operation abandon` of a
/// cleanup's operation.
pub(in super::super) fn abandons<S: Subject + 'static>(make: impl Fn() -> S) {
    use crate::repository::transport::SshTransportErrorKind as Kind;
    #[derive(Clone, Copy, Debug)]
    enum Reservation {
        None,
        Active,
        Fenced,
    }
    let action = lifecycle_action_name::<S>();
    // CC26: at `confirmed` and at `remote_deleting`, with no reservation, an
    // active one and a fenced one, an abandon with no live holder ends the
    // record `abandoned`, ends the row as supersession ends one, keeps the
    // context and its branches as they were, finishes the request that holds
    // the operation (not releasing it), and says whether the remote branch was
    // not deleted or may have been.
    for at_send in [false, true] {
        for reservation in [Reservation::None, Reservation::Active, Reservation::Fenced] {
            let case = format!(
                "{} / {reservation:?}",
                if at_send {
                    "remote_deleting"
                } else {
                    "confirmed"
                }
            );
            let (s, _, _) = ahead(&make);
            let consent = ready(&s).expectation();
            let op = match (at_send, reservation) {
                (false, Reservation::None) => {
                    begun_remote(&s, &ready(&s), "01ARZ3NDEKTSV4RRFFQ69G5FAX")
                }
                (true, Reservation::None) => {
                    let op = begun_remote(&s, &ready(&s), "01ARZ3NDEKTSV4RRFFQ69G5FAX");
                    let mut record = stored(&s, op);
                    record.set_step(ParentStep::RemoteDeleting);
                    state::with_transaction(s.service(), s.root(), |tx, id| {
                        <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
                    })
                    .unwrap();
                    op
                }
                (false, _) => {
                    let op = OperationId::new();
                    stopped_holding(&s, op, consent);
                    op
                }
                (true, _) => {
                    let op = OperationId::new();
                    let mut io = FakeIo {
                        delete_error: Some(super::run_tests::transport_error(
                            Kind::TransportUnavailable,
                        )),
                        ..FakeIo::default()
                    };
                    run_io(&s, op, consent, &mut io, &CancellationToken::new()).unwrap_err();
                    op
                }
            };
            let request = match reservation {
                Reservation::None => "01ARZ3NDEKTSV4RRFFQ69G5FAX".to_owned(),
                _ => hold(&s, op),
            };
            if matches!(reservation, Reservation::Fenced) {
                fence_by_key(&s);
            }
            let step = if at_send {
                "remote_deleting"
            } else {
                "confirmed"
            };
            assert_eq!(
                stored(&s, op).step(),
                if at_send {
                    ParentStep::RemoteDeleting
                } else {
                    ParentStep::Confirmed
                },
                "{case}"
            );
            let epoch = row_epoch(&s, op);
            let before = kept(&s);
            let prepared = abandon_prepared(s.service(), &s, op);
            let (confirmation, preview) = abandon_preview(&prepared);
            let details = &preview["details"];
            assert_eq!(details["action"], action, "{case}");
            assert_eq!(
                details["state"], step,
                "{case}: says whether it was deleted"
            );
            assert_eq!(details["item_id"], s.id().to_string(), "{case}");
            assert_eq!(details["request_id"], request, "{case}");
            assert_eq!(
                preview["effects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|effect| effect["effect"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                ["operation_closed"],
                "{case}: the request is finished, not released"
            );
            let answer = abandon_confirmed(s.service(), &s, op, &confirmation);
            assert_eq!(answer.code, ResultCode::Ok, "{case}: {answer:?}");
            let Some(MutationDataDto::Operation(data)) = &answer.data else {
                panic!("{case}: {answer:?}");
            };
            assert_eq!(
                (data.action, data.state.as_str()),
                (
                    Some(match S::KIND {
                        AuthoringKind::Ticket => crate::repository::OperationAction::Close,
                        AuthoringKind::Document => crate::repository::OperationAction::Promote,
                    }),
                    step
                ),
                "{case}"
            );
            assert_eq!(
                data.item_id.as_deref(),
                Some(s.id().to_string().as_str()),
                "{case}"
            );
            assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "{case}");
            assert!(
                stored(&s, op).refusal().is_some(),
                "{case}: external change"
            );
            match reservation {
                Reservation::None => assert_eq!(row_phase(&s, op), None, "{case}"),
                _ => {
                    assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "{case}");
                    assert!(row_epoch(&s, op) > epoch, "{case}: its epoch is raised");
                }
            }
            assert_eq!(
                kept(&s),
                before,
                "{case}: the context and its branches stay"
            );
            assert_eq!(
                request_standing(&s, &request),
                ("finished".to_owned(), Some("external_change".to_owned())),
                "{case}: the request is finished with the stored answer"
            );
            // Abandoned once, the operation owes nothing: another abandon is a no-op.
            let again = abandon_prepared(s.service(), &s, op);
            assert_eq!(again.code, ResultCode::AlreadyApplied, "{case}: {again:?}");
        }
    }
    // R-36: a live process of this host that holds the row is never taken from.
    // It is `busy`, naming it, at the preview and at the confirm, which changes
    // nothing: the record and its row stand and its request is not finished.
    for (case, preview_first) in [
        ("at the preview", false),
        ("at the confirm", true),
        ("in the call", true),
    ] {
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        let request = hold(&s, op);
        let after = probing(&s);
        let consent_to_abandon = if preview_first {
            let (confirmation, _) = abandon_preview(&abandon_prepared(&after, &s, op));
            Some(confirmation)
        } else {
            None
        };
        worked_under(&s, op);
        let phase = row_phase(&s, op);
        let epoch = row_epoch(&s, op);
        let answer = match consent_to_abandon {
            None => abandon_prepared(&after, &s, op).code_and_recovery(),
            // The call itself, as a process that came back to work under the
            // row between the confirm's observation and it would meet it.
            Some(_) if case == "in the call" => {
                let error = after.abandon_cleanup(s.root(), op, None).unwrap_err();
                assert_eq!(
                    error.kind,
                    crate::repository::RepositoryErrorKind::RepositoryBusy,
                    "{case}"
                );
                assert!(
                    error
                        .blocker()
                        .is_some_and(|blocker| blocker.operation_id == op),
                    "{case}"
                );
                (
                    ResultCode::Busy,
                    vec![crate::results::RecoveryAction::for_operation(
                        RecoveryActionKind::OperationShow,
                        op.to_string(),
                        [],
                    )],
                )
            }
            Some(confirmation) => {
                abandon_confirmed(&after, &s, op, &confirmation).code_and_recovery()
            }
        };
        assert!(
            answer
                .1
                .iter()
                .any(|action| { action.operation_id.as_deref() == Some(op.to_string().as_str()) }),
            "busy {case}: names the holder: {answer:?}"
        );
        let refused = answer.0;
        assert_eq!(refused, ResultCode::Busy, "{case}");
        assert_eq!(stored(&s, op).step(), ParentStep::Confirmed, "busy {case}");
        assert_eq!(row_phase(&s, op), phase, "busy {case}");
        assert_eq!(row_epoch(&s, op), epoch, "busy {case}");
        assert_eq!(
            request_standing(&s, &request).0,
            "accepted",
            "busy {case}: nothing is finished"
        );
        // It lets go: the abandon then goes through.
        worked_under(&s, op);
        state::with_transaction(s.service(), s.root(), |tx, _| {
            tx.execute(
                "UPDATE remote_operation_records SET pid=?2 WHERE operation_ulid=?1",
                rusqlite::params![op.to_string(), 4243],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let (confirmation, _) = abandon_preview(&abandon_prepared(&after, &s, op));
        let done = abandon_confirmed(&after, &s, op, &confirmation);
        assert_eq!(done.code, ResultCode::Ok, "busy {case}: gone: {done:?}");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "busy {case}");
    }
    // A preview whose step, phase, epoch or generation no longer holds is
    // `external_change`, with nothing changed.
    type Moves<S> = (&'static str, fn(&S, OperationId));
    let moves: [Moves<S>; 5] = [
        ("step", |s, op| {
            let mut record = stored(s, op);
            record.set_step(ParentStep::RemoteDeleting);
            state::with_transaction(s.service(), s.root(), |tx, id| {
                <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
            })
            .unwrap();
        }),
        ("phase", |s, op| {
            state::with_transaction(s.service(), s.root(), |tx, _| {
                tx.execute(
                    "UPDATE remote_operation_records SET phase=CASE WHEN phase='advertising' THEN 'persisting' ELSE 'advertising' END WHERE operation_ulid=?1",
                    [op.to_string()],
                )
                .unwrap();
                Ok(())
            })
            .unwrap();
        }),
        ("epoch", |s, op| {
            state::with_transaction(s.service(), s.root(), |tx, _| {
                tx.execute(
                    "UPDATE remote_operation_records SET owner_epoch=owner_epoch+1 WHERE operation_ulid=?1",
                    [op.to_string()],
                )
                .unwrap();
                Ok(())
            })
            .unwrap();
        }),
        ("generation", |s, _| fence_by_key(s)),
        ("ended", |s, op| {
            let mut record = stored(s, op);
            record.refuse();
            state::with_transaction(s.service(), s.root(), |tx, id| {
                <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
            })
            .unwrap();
        }),
    ];
    for (case, change) in moves {
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        let request = hold(&s, op);
        let (confirmation, _) = abandon_preview(&abandon_prepared(s.service(), &s, op));
        let AbandonableCleanup::Pending(seen) =
            s.service().abandonable_cleanup(s.root(), op).unwrap()
        else {
            panic!("{case}: pending");
        };
        change(&s, op);
        let step = stored(&s, op).step();
        let phase = row_phase(&s, op);
        // The call, told how the row stood, leaves it alone.
        assert_eq!(
            s.service()
                .abandon_cleanup(s.root(), op, Some(&seen.standing))
                .unwrap(),
            CleanupAbandonOutcome::Changed,
            "{case}"
        );
        let answer = abandon_confirmed(s.service(), &s, op, &confirmation);
        assert_eq!(
            answer.code,
            ResultCode::ExternalChange,
            "{case}: {answer:?}"
        );
        assert_eq!(stored(&s, op).step(), step, "{case}: nothing changed");
        assert_eq!(row_phase(&s, op), phase, "{case}: nothing changed");
        assert_eq!(request_standing(&s, &request).0, "accepted", "{case}");
    }
    // CC26, past the remote branch's deletion: it refuses, naming the same
    // request that holds the cleanup (or a resume, when none does), and changes
    // nothing. A preview that was taken before it passed answers the same.
    for (case, held) in [("held", true), ("unheld", false)] {
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        let stale = {
            let early = OperationId::new();
            let (s2, _, _) = ahead(&make);
            let preview = ready(&s2).expectation();
            stopped_holding(&s2, early, preview);
            let request = hold(&s2, early);
            let (confirmation, _) = abandon_preview(&abandon_prepared(s2.service(), &s2, early));
            let mut record = stored(&s2, early);
            record.set_step(ParentStep::RemoteDeleted);
            record.set_remote_branch(RemoteBranchOutcome::Deleted);
            state::with_transaction(s2.service(), s2.root(), |tx, id| {
                <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
            })
            .unwrap();
            (s2, early, request, confirmation)
        };
        on_boundary(&s, |_, point| {
            if point == FailurePoint::AfterRemoteDeletion {
                panic!("the process is lost");
            }
        });
        lost(|| {
            let _ = run_io(
                &s,
                op,
                consent,
                &mut FakeIo::default(),
                &CancellationToken::new(),
            );
        });
        clear_boundary();
        assert_eq!(stored(&s, op).step(), ParentStep::RemoteDeleted, "{case}");
        let request = held.then(|| hold(&s, op));
        let epoch = row_epoch(&s, op);
        let way_out = |recovery: &[crate::results::RecoveryAction],
                       op: OperationId,
                       request: Option<&str>| {
            match request {
                Some(request) => recovery.iter().any(|action| {
                    action.action == RecoveryActionKind::RequestRetry
                        && action.arguments.get("request_id").and_then(|v| v.as_str())
                            == Some(request)
                }),
                None => recovery.iter().any(|action| {
                    action.action == RecoveryActionKind::OperationResume
                        && action.operation_id.as_deref() == Some(op.to_string().as_str())
                }),
            }
        };
        let answer = abandon_prepared(s.service(), &s, op);
        assert_eq!(
            answer.code,
            ResultCode::RecoveryRequired,
            "{case}: {answer:?}"
        );
        assert!(
            way_out(&answer.recovery, op, request.as_deref()),
            "{case}: names the way out: {answer:?}"
        );
        assert_eq!(stored(&s, op).step(), ParentStep::RemoteDeleted, "{case}");
        assert_eq!(row_epoch(&s, op), epoch, "{case}");
        if let Some(request) = &request {
            assert_eq!(request_standing(&s, request).0, "accepted", "{case}");
        }
        let (s2, early, request2, confirmation) = stale;
        let answer = abandon_confirmed(s2.service(), &s2, early, &confirmation);
        assert_eq!(
            answer.code,
            ResultCode::RecoveryRequired,
            "{case} stale: {answer:?}"
        );
        assert!(
            way_out(&answer.recovery, early, Some(&request2)),
            "{case} stale: {answer:?}"
        );
        assert_eq!(
            stored(&s2, early).step(),
            ParentStep::RemoteDeleted,
            "{case} stale"
        );
        assert_eq!(
            request_standing(&s2, &request2).0,
            "accepted",
            "{case} stale"
        );
    }
    // CC26 and decision 13, from the removal on: at `worktree_removing`,
    // `worktree_removed` and `branch_deleted` the abandon refuses as it does at
    // `remote_deleted`, naming the request that holds the cleanup, and changes
    // nothing: the removal may have begun, and the retirement is the request's.
    for step in [
        ParentStep::WorktreeRemoving,
        ParentStep::WorktreeRemoved,
        ParentStep::BranchDeleted,
    ] {
        let case = format!("{step:?}");
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        let request = hold(&s, op);
        // Each step is written through the record's graph, as the run does.
        let mut record = stored(&s, op);
        for next in [
            ParentStep::RemoteDeleted,
            ParentStep::WorktreeRemoving,
            ParentStep::WorktreeRemoved,
            ParentStep::BranchDeleted,
        ] {
            record.set_step(next);
            record.set_remote_branch(RemoteBranchOutcome::Deleted);
            record.set_cleanup(None);
            state::with_transaction(s.service(), s.root(), |tx, id| {
                <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
            })
            .unwrap();
            if next == step {
                break;
            }
        }
        let epoch = row_epoch(&s, op);
        let answer = abandon_prepared(s.service(), &s, op);
        assert_eq!(
            answer.code,
            ResultCode::RecoveryRequired,
            "{case}: {answer:?}"
        );
        assert!(
            answer.recovery.iter().any(|action| {
                action.action == RecoveryActionKind::RequestRetry
                    && action.arguments.get("request_id").and_then(|v| v.as_str())
                        == Some(request.as_str())
            }),
            "{case}: names the request: {answer:?}"
        );
        assert_eq!(stored(&s, op).step(), step, "{case}");
        assert_eq!(row_epoch(&s, op), epoch, "{case}");
        assert_eq!(request_standing(&s, &request).0, "accepted", "{case}");
    }
    // E-17 and R-36: a cleanup's own row is never abandonable by the
    // synchronization path, which would end the row and leave its record
    // unfinished; only `operation abandon` of the cleanup ends it, with the
    // record.
    {
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        let abandonable = state::with_transaction(s.service(), s.root(), |tx, id| {
            let stored = state::read_operation(tx, id, op)?.unwrap();
            crate::repository::remote::reservation::abandonable(tx, &stored)
        })
        .unwrap();
        assert!(!abandonable, "E-17: the cleanup's row");
    }
    // CC26 and CC27, through the boundary with real requests: the cleanup's
    // request is stopped (before its reservation, holding it, and holding it
    // across a configuration fence, which offers `operation abandon` of the
    // operation after a look at the repository, R10), the offered abandon is
    // taken, and the request sent again answers `external_change` with nothing
    // done (CC27).
    for reservation in [Reservation::None, Reservation::Active, Reservation::Fenced] {
        let case = format!("{reservation:?}");
        let (s, _, _) = ahead(&make);
        let consent = confirmation_of(&s);
        let request = RequestId::new();
        let token = CancellationToken::new();
        let at = token.clone();
        let stop_at = match reservation {
            Reservation::None => FailurePoint::AfterConfirmed,
            _ => FailurePoint::BeforeRemoteDeletion,
        };
        on_boundary(&s, move |_, point| {
            if point == stop_at {
                at.cancel();
            }
        });
        let stopped = confirm_call(&s, request, &consent, &token);
        clear_boundary();
        assert_eq!(stopped.code, ResultCode::Cancelled, "{case}: {stopped:?}");
        let Some(MutationDataDto::ContextCleanup(data)) = &stopped.data else {
            panic!("{case}: {stopped:?}");
        };
        let mut op = OperationId::parse(&data.operation_id).unwrap();
        if matches!(reservation, Reservation::Fenced) {
            fence_by_key(&s);
            let answer = confirm_call(&s, request, &consent, &CancellationToken::new());
            assert_eq!(
                answer.code,
                ResultCode::RecoveryRequired,
                "{case}: {answer:?}"
            );
            // The offered action, exactly: inspect, then abandon of the operation.
            let offered: Vec<_> = answer
                .recovery
                .iter()
                .filter(|action| action.action == RecoveryActionKind::OperationAbandon)
                .collect();
            let [offered] = offered[..] else {
                panic!("{case}: {answer:?}");
            };
            op = OperationId::parse(offered.operation_id.as_deref().unwrap()).unwrap();
        }
        assert_eq!(stored(&s, op).step(), ParentStep::Confirmed, "{case}");
        let before = kept(&s);
        let (confirmation, _) = abandon_preview(&abandon_prepared(s.service(), &s, op));
        let answer = abandon_confirmed(s.service(), &s, op, &confirmation);
        assert_eq!(answer.code, ResultCode::Ok, "{case}: {answer:?}");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "{case}");
        match reservation {
            Reservation::None => assert_eq!(row_phase(&s, op), None, "{case}"),
            _ => assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "{case}"),
        }
        assert_eq!(kept(&s), before, "{case}");
        assert_eq!(
            request_standing(&s, &request.to_string()),
            ("finished".to_owned(), Some("external_change".to_owned())),
            "{case}"
        );
        // The same request sent again: `external_change`, nothing done.
        let resent = confirm_call(&s, request, &consent, &CancellationToken::new());
        assert_eq!(
            resent.code,
            ResultCode::ExternalChange,
            "{case}: {resent:?}"
        );
        assert_eq!(kept(&s), before, "{case}");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "{case}");
    }
    // CC27: a cleanup that stopped holding its reservation row is listed
    // once, as the `close` or `promote` it records, with its step, resume
    // offered and the command `context cleanup` (the parent skip hides the
    // row beside it).
    {
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        hold(&s, op);
        let entries = listed_entries(&s, op);
        let [entry] = &entries[..] else {
            panic!("CC27: listed once: {entries:?}");
        };
        assert_eq!(entry.state, "confirmed", "CC27");
        assert_eq!(
            entry.next_action,
            Some(crate::repository::OperationNextAction::Resume),
            "CC27"
        );
        assert_eq!(
            entry.attribution.command.as_deref(),
            Some("context cleanup"),
            "CC27"
        );
    }
    // (a0) and B1: a refused record whose row a lost process left in a
    // reservation phase is still abandoned: its row ends, its record stays as
    // it is. With no row left, the abandon is a no-op.
    {
        let (s, _, _) = ahead(&make);
        let consent = ready(&s).expectation();
        let op = OperationId::new();
        stopped_holding(&s, op, consent);
        let request = hold(&s, op);
        let mut record = stored(&s, op);
        record.refuse();
        state::with_transaction(s.service(), s.root(), |tx, id| {
            <S::Lifecycle as CleanupLifecycle>::save_record(tx, id, &record)
        })
        .unwrap();
        assert!(row_holds(&s, op), "B1: the row is stranded");
        // The listing (checkpoint section 8, I-1): the abandoned record is
        // listed once, while its row is in a reservation phase, under the
        // command it was asked as, with no resume to offer; the way out is
        // `operation abandon` of this operation.
        let entries = listed_entries(&s, op);
        let [entry] = &entries[..] else {
            panic!("B1: listed once: {entries:?}");
        };
        assert_eq!(entry.state, "abandoned", "B1");
        assert_eq!(entry.next_action, None, "B1: no resume");
        assert_eq!(
            entry.attribution.command.as_deref(),
            Some("context cleanup"),
            "B1"
        );
        let (confirmation, preview) = abandon_preview(&abandon_prepared(s.service(), &s, op));
        assert_eq!(preview["details"]["state"], "abandoned", "B1");
        let answer = abandon_confirmed(s.service(), &s, op, &confirmation);
        assert_eq!(answer.code, ResultCode::Ok, "B1: {answer:?}");
        assert_eq!(stored(&s, op).step(), ParentStep::Abandoned, "B1");
        assert_eq!(row_phase(&s, op).as_deref(), Some("cancelled"), "B1");
        assert_eq!(
            request_standing(&s, &request),
            ("finished".to_owned(), Some("external_change".to_owned())),
            "B1"
        );
        let again = abandon_prepared(s.service(), &s, op);
        assert_eq!(again.code, ResultCode::AlreadyApplied, "B1: {again:?}");
        assert!(
            listed_entries(&s, op).is_empty(),
            "B1: ended, so no longer listed"
        );
    }
    // As today: every other lifecycle record is refused by `operation abandon`
    // as it is without this verb, an unfinished direct close or promotion among
    // them. The answers are what the build before this task gave.
    {
        let s = make();
        let op = s.leave_lifecycle_unfinished();
        assert_eq!(
            stored_action(&s, op),
            "other",
            "a lifecycle record of its own verb"
        );
        let answer = abandon_prepared(s.service(), &s, op);
        assert_eq!(answer.code, ResultCode::OperationNotFound, "{answer:?}");
        assert!(answer.data.is_none(), "{answer:?}");
    }
}

/// Whether the record under `op` is a cleanup's (`cleanup`) or another verb's
/// (`other`).
fn stored_action<S: Subject>(s: &S, op: OperationId) -> &'static str {
    let cleanup: bool = state::with_transaction(s.service(), s.root(), |tx, _| {
        Ok(tx
            .query_row(
                &format!(
                    "SELECT action='cleanup' FROM {} WHERE operation_id=?1",
                    s.table()
                ),
                [op.to_string()],
                |row| row.get(0),
            )
            .unwrap())
    })
    .unwrap();
    if cleanup { "cleanup" } else { "other" }
}

/// An envelope's code and the recovery it offers.
trait CodeAndRecovery {
    fn code_and_recovery(&self) -> (ResultCode, Vec<crate::results::RecoveryAction>);
}
impl<T> CodeAndRecovery for Envelope<T> {
    fn code_and_recovery(&self) -> (ResultCode, Vec<crate::results::RecoveryAction>) {
        (self.code, self.recovery.clone())
    }
}
