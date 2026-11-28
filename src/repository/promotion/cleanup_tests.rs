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
        ContextCleanupResult,
    },
    lifecycle::{CancellationProbe, LifecycleRecord, ParentStep},
    record::{CleanupCategory, RemoteBranchOutcome},
    run::Unobserved,
};
use crate::{
    canonical::ItemId,
    repository::{
        AuthoringKind, CancellationToken, ContextCleanupInput, FailurePoint, Mutation,
        MutationDataDto, OperationId, PrepareDataDto, PreviewDetailsDto, PreviewEffect,
        RepositoryService, RequestId,
        remote::state,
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
                    if point == FailurePoint::AfterConfirmed {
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
