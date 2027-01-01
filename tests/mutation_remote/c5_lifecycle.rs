//! `document promote` and `ticket close`: the design's prepare rows, the rows
//! of a first run, and its re-entry, standing and answers tables, a
//! `c5_lifecycle_` case per row and verb.
//!
//! `operation resume` of a parent is in `c5_resume`, cancellation in `c5_cancel`
//! and the made-ready report in `c5_made_ready`.

use std::{
    cell::OnceCell,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
};

use super::*;
use lifecycle_world::*;
use results::{CheckpointEffect, CleanupEffect, IntegrationEffect};
use time::OffsetDateTime;

const BOTH: &[ssh_harness::Case] = both_verbs!["c5_lifecycle_";
    "prepare_ready" => prepare_ready,
    "never_pushed_context_is_published_then_deleted" => never_pushed_context_is_published_then_deleted,
    "prepare_primary_dirty" => prepare_primary_dirty,
    "prepare_mixed_blockers" => prepare_mixed_blockers,
    "prepare_context_missing" => prepare_context_missing,
    "prepare_stale_index" => prepare_stale_index,
    "prepare_index_not_marked" => prepare_index_not_marked,
    "prepare_unknown_id" => prepare_unknown_id,
    "prepare_wrong_kind" => prepare_wrong_kind,
    "stale_at_confirm" => stale_at_confirm,
    "published" => published,
    "local_only" => local_only,
    "already_current" => already_current,
    "publication_rejected" => publication_rejected,
    "blocked_at_run" => blocked_at_run,
    "conformance" => conformance_of,
    "crash_before_record" => crash_before_record,
    "crash_before_record_stale" => crash_before_record_stale,
    "crash_before_record_blocked" => crash_before_record_blocked,
    "crash_before_record_past_ten_minutes" => crash_before_record_past_ten_minutes,
    "deleted_record_past_ten_minutes" => deleted_record_past_ten_minutes,
    "expired_confirmation" => expired_confirmation,
    "unfinished_continues" => unfinished_continues,
    "kept_record_past_ten_minutes" => kept_record_past_ten_minutes,
    "stopped_past_integration" => stopped_past_integration,
    "complete_with_record_accepted" => complete_with_record_accepted,
    "identity_unusable_after_prepare" => identity_unusable_after_prepare,
    "identity_finished_resend_keeps_its_outcome" => identity_finished_resend,
    "identity_child_stop_continues" => identity_child_stop_continues,
    "refused_with_record_accepted" => refused_with_record_accepted,
    "consent_refused_at_run" => consent_refused_at_run,
    "superseded" => superseded,
    "cleanup_ignored_files" => cleanup_ignored_files,
    "primary_advanced" => primary_advanced,
    "push_rejected_continues" => push_rejected_continues,
    "deletion_rejected" => deletion_rejected,
    "index_pending" => index_pending,
    "local_sync_pending" => local_sync_pending,
    "unlock_stop" => unlock_stop,
    "child_host_stop" => child_host_stop,
    "child_transport_stop" => child_transport_stop,
    "child_remote_branch_deleted" => child_remote_branch_deleted,
    "publication_transport" => publication_transport,
    "deletion_transport" => deletion_transport,
    "deletion_unlock" => deletion_unlock,
    "deletion_host" => deletion_host,
    "cache_loss_request" => cache_loss_request,
    "cache_loss_integrated" => cache_loss_integrated,
    "cache_loss_remote_gone" => cache_loss_remote_gone,
    "integrating_before_ref" => integrating_before_ref,
    "integrating_after_ref" => integrating_after_ref,
    "external_refusal_with_record_accepted" => external_refusal_with_record_accepted,
    "poll_yielding_past_integration" => poll_yielding_past_integration,
    "interrupted_by_a_changed_remote" => interrupted_by_a_changed_remote,
];

/// Rows that reach only `LifecycleBinding`'s shared code, so one verb is enough
/// (decision 27). A row with a branch of its verb's keeps both, as
/// `poll_yielding_past_integration` does, on `made_ready`.
const ONE_VERB: &[ssh_harness::Case] = &[
    // `resolve_root` answers before the verb is asked anything.
    ("c5_lifecycle_prepare_not_enabled_close", || {
        prepare_not_enabled(Verb::Close)
    }),
    ("c5_lifecycle_prepare_not_registered_close", || {
        prepare_not_registered(Verb::Close)
    }),
    // A new ID's `busy` for each verb's own record is
    // `c5_cancel_new_id_before_integration`. What is left of it is the binding's.
    ("c5_lifecycle_busy_with_no_parent_close", || {
        busy_with_no_parent(Verb::Close)
    }),
    // The repository's lease is the runner's, before either verb's record.
    ("c5_lifecycle_busy_lease_on_reentry_close", || {
        busy_lease_on_reentry(Verb::Close)
    }),
    ("c5_lifecycle_busy_with_a_standing_parent_close", || {
        busy_with_a_standing_parent(Verb::Close)
    }),
    // Each verb's `parent` only names its table. The arms an error reaches are
    // the binding's: `row`, `stopped` and `recorded_effects`.
    ("c5_lifecycle_parent_unreadable_on_reentry_close", || {
        parent_unreadable_on_reentry(Verb::Close)
    }),
    ("c5_lifecycle_parent_unreadable_after_stop_close", || {
        parent_unreadable_after_stop(Verb::Close)
    }),
    ("c5_lifecycle_parent_unreadable_on_mismatch_close", || {
        parent_unreadable_on_mismatch(Verb::Close)
    }),
];

const ONE: &[ssh_harness::Case] = &[
    (
        "c5_lifecycle_tracking_a_promotion_then_a_close_is_ready",
        tracking_promotion_then_close,
    ),
    (
        "c5_lifecycle_tracking_a_just_closed_ticket_is_closed",
        tracking_just_closed,
    ),
    ("c5_lifecycle_tracking_item_sync", tracking_item_sync),
    (
        "c5_lifecycle_contained_context_without_tracking_is_deleted_at_its_push",
        contained_context_without_tracking_is_deleted_at_its_push,
    ),
    (
        "c5_lifecycle_tracking_published_untracked_context_is_unknown",
        tracking_published_untracked_context_is_unknown,
    ),
    (
        "c5_lifecycle_tracking_a_fetched_deletion_is_deleted",
        tracking_a_fetched_deletion_is_deleted,
    ),
    (
        "c5_lifecycle_tracking_item_sync_advances_a_fetched_ref",
        tracking_item_sync_advances,
    ),
    ("c5_lifecycle_tracking_repo_sync", tracking_repo_sync),
    ("c5_lifecycle_tracking_refused_push", tracking_refused_push),
    (
        "c5_lifecycle_tracking_ambiguous_push",
        tracking_ambiguous_push,
    ),
    (
        "c5_lifecycle_tracking_stop_before_the_update",
        tracking_stop_before_the_update,
    ),
    (
        "c5_lifecycle_tracking_split_endpoints",
        tracking_split_endpoints,
    ),
    ("c5_lifecycle_tracking_moved_past_before_the_update", || {
        tracking_moved_before_the_update(true)
    }),
    (
        "c5_lifecycle_tracking_moved_beside_before_the_update",
        || tracking_moved_before_the_update(false),
    ),
    (
        "c5_lifecycle_tracking_fenced_at_verification",
        tracking_fenced_at_verification,
    ),
    ("c5_lifecycle_identity_prepare_missing_promote", || {
        identity_prepare_promote(None)
    }),
    ("c5_lifecycle_identity_prepare_bracketed_promote", || {
        identity_prepare_promote(Some(BRACKETED_NAME))
    }),
    ("c5_lifecycle_identity_prepare_trimmed_promote", || {
        identity_prepare_promote(Some(TRIMMED_NAME))
    }),
    ("c5_lifecycle_identity_prepare_bracketed_close", || {
        identity_prepare_close(BRACKETED_NAME)
    }),
    ("c5_lifecycle_identity_prepare_trimmed_close", || {
        identity_prepare_close(TRIMMED_NAME)
    }),
    (
        "c5_lifecycle_remote_select_then_sync_finds_no_key",
        remote_select_then_sync_finds_no_key,
    ),
    (
        "c5_lifecycle_identity_prepare_check_is_last_promote",
        identity_prepare_check_is_last,
    ),
    (
        "c5_lifecycle_identity_contained_needs_none_promote",
        identity_contained_needs_none,
    ),
    (
        "c5_lifecycle_identity_existing_closure_needs_none_close",
        identity_existing_closure_needs_none,
    ),
    (
        "c5_lifecycle_identity_changed_since_prepare_close",
        identity_changed_since_prepare,
    ),
    (
        "c5_lifecycle_identity_lost_past_the_record_promote",
        identity_lost_past_the_record,
    ),
    (
        "c5_lifecycle_identity_domain_refuses_before_its_record_promote",
        identity_domain_refuses_before_its_record,
    ),
    (
        "c5_lifecycle_identity_race_past_the_check_close",
        identity_race_past_the_check,
    ),
    (
        "c5_lifecycle_identity_none_needed_after_a_checkpoint_close",
        identity_none_needed_after_a_checkpoint,
    ),
    (
        "c5_lifecycle_prepare_identity_required_close",
        prepare_identity_required,
    ),
    (
        "c5_lifecycle_prepare_already_closed_close",
        prepare_already_closed,
    ),
    (
        "c5_lifecycle_identity_removed_after_prepare_close",
        identity_removed_after_prepare,
    ),
    ("c5_lifecycle_prepare_slug_close", prepare_slug),
    (
        "c5_lifecycle_stop_with_written_checkpoint_close",
        stop_with_written_checkpoint,
    ),
    (
        "c5_lifecycle_refused_checkpoint_merge_close",
        refused_checkpoint_merge,
    ),
    ("c5_lifecycle_child_conflict_close", child_conflict),
    (
        "c5_lifecycle_comment_publication_pending_close",
        comment_publication_pending,
    ),
    (
        "c5_lifecycle_cache_loss_checkpoint_close",
        cache_loss_checkpoint,
    ),
    (
        "c5_lifecycle_busy_after_a_checkpoint_close",
        busy_after_a_checkpoint,
    ),
    (
        "a_pull_request_close_publishes_only_the_ticket_branch",
        a_pull_request_close_publishes_only_the_ticket_branch,
    ),
];

const SINGLE: [ssh_harness::Case; ONE_VERB.len() + ONE.len()] = joined_cases(ONE_VERB, ONE);
const LIFECYCLE: [ssh_harness::Case; BOTH.len() + SINGLE.len()] = joined_cases(BOTH, &SINGLE);
pub(crate) const CASES: &[ssh_harness::Case] = &LIFECYCLE;

pub(super) const FIRST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FJ1";
pub(super) const SECOND: &str = "01ARZ3NDEKTSV4RRFFQ69G5FJ2";
const UNKNOWN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FJ9";

const PREVIEW: &str = "lifecycle_preview.schema.json";
const BLOCKED: &str = "lifecycle_blocked.schema.json";
const MUTATION: &str = "lifecycle_mutation.schema.json";

/// `prepare`, checked against the published schemas, naming no request.
pub(super) fn prepared(
    service: &RepositoryService,
    verb: Verb,
    root: &std::path::Path,
    id: &str,
) -> Envelope<PrepareDataDto> {
    let envelope = service.prepare(&verb.mutation(root, id));
    let rendered = serde_json::to_vec(&envelope).expect("an envelope serializes");
    ssh_privacy::clean(
        &rendered,
        &[BODY.as_bytes().to_vec(), TITLE.as_bytes().to_vec()],
    )
    .expect("neither source nor title in a preview");
    let value = serde_json::to_value(&envelope).expect("an envelope serializes");
    schema::check_published("envelope.schema.json", &value).expect("the envelope schema");
    match &envelope.data {
        Some(PrepareDataDto::Preview(_)) => {
            schema::check_published(PREVIEW, &value["data"]).expect("the preview schema");
        }
        Some(PrepareDataDto::LifecycleBlocked(_)) => {
            schema::check_published(BLOCKED, &value["data"]).expect("the blocked schema");
        }
        Some(PrepareDataDto::HostReplacement(_)) => panic!("no host is named"),
        // A lifecycle's preview names what is in its way in its own list.
        Some(PrepareDataDto::Blocked(_)) => panic!("a lifecycle names its own blockers"),
        // Of a preview a lock held back, which no case here meets.
        Some(PrepareDataDto::Busy(_)) => panic!("a lock held a preview back"),
        None => {}
    }
    assert_eq!(envelope.command, verb.command());
    assert_eq!(envelope.request_id, None);
    assert_eq!(envelope.operation_id, None);
    envelope
}

/// One call of `execute`, checked against the published schemas, with what
/// a lifecycle's result may never hold scanned for.
pub(super) fn called(
    service: &RepositoryService,
    id: &str,
    confirmation: Option<&str>,
    mutation: Mutation,
) -> Envelope<MutationDataDto> {
    let envelope = service.execute(
        MutationCall {
            request_id: request(id),
            confirmation: confirmation.map(|id| ConfirmationId::parse(id).unwrap()),
            mutation,
        },
        &mut SessionCredentials::new(Provider),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    let rendered = serde_json::to_vec(&envelope).expect("an envelope serializes");
    ssh_privacy::clean(
        &rendered,
        &[
            BODY.as_bytes().to_vec(),
            TITLE.as_bytes().to_vec(),
            b"fixture@example.invalid".to_vec(),
        ],
    )
    .expect("neither source nor closed_by in a result");
    let value = serde_json::to_value(&envelope).expect("an envelope serializes");
    schema::check_published("envelope.schema.json", &value).expect("the envelope schema");
    if !value["data"].is_null() {
        // A busy held back by a lock carries its reason, and the command's
        // own data, if any, inside it.
        if value["data"]["reason"].is_string() {
            schema::check_published("busy_reason.schema.json", &value["data"])
                .expect("the busy reason schema");
            if !value["data"]["data"].is_null() {
                check_lifecycle_data(&value["data"]["data"]);
            }
        } else {
            check_lifecycle_data(&value["data"]);
        }
    }
    envelope
}

/// A lifecycle's data against its schema: a pull-request close's or
/// promote's answers are its own data, by its tag.
fn check_lifecycle_data(data: &serde_json::Value) {
    let data_schema = match data["type"].as_str() {
        Some("pull_request_closure") => PULL_REQUEST_CLOSURE,
        Some("pull_request_promotion") => PULL_REQUEST_PROMOTION,
        _ => MUTATION,
    };
    schema::check_published(data_schema, data).expect("the lifecycle data schema");
}

/// The confirmation of a preview that must be given.
pub(super) fn confirmation_of(envelope: &Envelope<PrepareDataDto>) -> String {
    assert_eq!(
        envelope.code,
        ResultCode::Ok,
        "a preview: {:?}",
        envelope.data
    );
    envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .expect("a preview")
        .confirmation_id
        .clone()
}

fn blockers_of(envelope: &Envelope<PrepareDataDto>) -> Vec<LifecycleBlocker> {
    match &envelope.data {
        Some(PrepareDataDto::LifecycleBlocked(data)) => data.blockers.clone(),
        _ => Vec::new(),
    }
}

pub(super) fn lifecycle_of(envelope: &Envelope<MutationDataDto>) -> Option<&LifecycleMutationDto> {
    match envelope.data.as_ref() {
        Some(MutationDataDto::Lifecycle(data)) => Some(data),
        _ => None,
    }
}

fn prepare_actions(envelope: &Envelope<PrepareDataDto>) -> Vec<RecoveryActionKind> {
    envelope
        .recovery
        .iter()
        .map(|action| action.action)
        .collect()
}

fn confirmations(db: &rusqlite::Connection) -> Result<i64, FixtureError> {
    fixed(
        db.query_row("SELECT COUNT(*) FROM confirmation_records", [], |row| {
            row.get(0)
        }),
    )
}

// Prepare.

/// A preview shows what the verb will do, changes nothing, and holds no
/// title, body or content.
fn prepare_ready(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    let repo = w.repo()?;
    let main = fixed(repo.refname_to_id(MAIN))?;
    let tip = fixed(repo.refname_to_id(verb.branch()))?;
    let envelope = prepared(&w.service, verb, &w.root, verb.id());
    assert_eq!(envelope.code, ResultCode::Ok);
    assert_eq!(envelope.outcome, Outcome::Success);
    let preview = envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .ok_or(FixtureError)?;
    assert_eq!(preview.command, verb.command());
    assert_eq!(preview.scope.item_id.as_deref(), Some(verb.id()));
    let effects: Vec<PreviewEffect> = preview.effects.iter().map(|effect| effect.effect).collect();
    let mut planned = vec![PreviewEffect::ContextSynchronized];
    if verb == Verb::Close {
        planned.push(PreviewEffect::ClosureRecorded);
    }
    planned.extend([
        PreviewEffect::PrimaryIntegrated,
        PreviewEffect::PrimaryPublished,
        PreviewEffect::RemoteBranchDeleted,
        PreviewEffect::WorktreeRemoved,
        PreviewEffect::BranchDeleted,
    ]);
    assert_eq!(effects, planned);
    let PreviewDetailsDto::Lifecycle(details) = &preview.details else {
        return Err(FixtureError);
    };
    assert_eq!(details.item_id, verb.id());
    assert_eq!(
        details.branch,
        verb.branch().strip_prefix("refs/heads/").unwrap()
    );
    assert_eq!(details.primary_branch, "main");
    assert_eq!(details.remote.as_deref(), Some("origin"));
    assert_eq!(details.context_oid, tip.to_string());
    assert_eq!(details.primary_oid, main.to_string());
    assert_eq!(
        details.integration,
        LifecyclePlannedIntegration::MergeCommit
    );
    assert_eq!(details.publication, LifecyclePlannedPublication::Publish);
    assert_eq!(details.changes.len(), 1, "{:?}", details.changes);
    assert_eq!(details.changes[0].change, LifecyclePathChangeKind::Added);
    match verb {
        Verb::Promote => {
            assert_eq!(details.kind, ItemDtoKind::Document);
            assert_eq!(details.changes[0].path, DOCUMENT_PATH);
            assert_eq!(details.closure, None);
        }
        Verb::Close => {
            assert_eq!(details.kind, ItemDtoKind::Ticket);
            assert_eq!(
                details.closure,
                Some(LifecyclePlannedClosureDto {
                    recording: LifecycleRecording::Record,
                    closed_by: "Fixture <fixture@example.invalid>".into(),
                })
            );
        }
    }
    // Nothing but the one confirmation.
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, main);
    assert_eq!(fixed(repo.refname_to_id(verb.branch()))?, tip);
    let db = w.db()?;
    assert_eq!(confirmations(&db)?, 1);
    golden_at(
        &w.root,
        &format!("{}_preview", verb.golden()),
        Some(PREVIEW),
        &envelope,
    );
    Ok(())
}

/// A dirty primary is `recovery_required`, naming it, with no confirmation.
fn prepare_primary_dirty(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    dirty_primary(&local.root)?;
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(envelope.code, ResultCode::RecoveryRequired);
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::PrimaryDirty]);
    assert_eq!(
        prepare_actions(&envelope),
        [RecoveryActionKind::RepoInspect]
    );
    assert_eq!(confirmations(&local.db()?)?, 0);
    golden_at(
        &local.root,
        &format!("{}_blocked", verb.golden()),
        Some(BLOCKED),
        &envelope,
    );
    Ok(())
}

/// Every blocker is named, whatever else is among them.
fn prepare_mixed_blockers(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    dirty_primary(&local.root)?;
    fixed(std::fs::write(
        verb.worktree(&local.root).join("dirty-context.txt"),
        b"dirty\n",
    ))?;
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(envelope.code, ResultCode::RecoveryRequired);
    assert_eq!(
        blockers_of(&envelope),
        [
            LifecycleBlocker::ContextDirty,
            LifecycleBlocker::PrimaryDirty
        ]
    );
    assert_eq!(
        prepare_actions(&envelope),
        [RecoveryActionKind::RepoInspect]
    );
    Ok(())
}

/// An item on primary with no context: `ticket save` or `document save`
/// makes one, and the repository is what is looked at.
fn prepare_context_missing(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    fast_forward_primary(&repo, verb)?;
    retire_context(&repo, &local.root, verb)?;
    // The index tells a missing context from an unknown ID, and it reads the
    // item from primary once it has looked.
    let refreshed = called(
        &local.service,
        SECOND,
        None,
        Mutation::IndexRefresh(IndexRefreshInput {
            root: local.root.clone(),
        }),
    );
    assert_eq!(refreshed.code, ResultCode::Ok);
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(envelope.code, ResultCode::RecoveryRequired);
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::ContextMissing]);
    assert_eq!(
        prepare_actions(&envelope),
        [RecoveryActionKind::RepoInspect]
    );
    Ok(())
}

/// The world of the two rows below: an item on primary whose context was
/// retired outside Manyhands, which the index has not looked at since.
fn retired_unrefreshed(verb: Verb) -> Result<Local, FixtureError> {
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    fast_forward_primary(&repo, verb)?;
    retire_context(&repo, &local.root, verb)?;
    Ok(local)
}

/// An index marked behind cannot say an ID is unknown: the blockers stand.
fn prepare_stale_index(verb: Verb) -> Result<(), FixtureError> {
    let local = retired_unrefreshed(verb)?;
    fixed(
        local
            .db()?
            .execute("UPDATE repositories SET refresh_required = 1", []),
    )?;
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(envelope.code, ResultCode::RecoveryRequired);
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::ContextMissing]);
    Ok(())
}

/// The design's known limit: an index not marked behind is believed, until
/// `index refresh`.
fn prepare_index_not_marked(verb: Verb) -> Result<(), FixtureError> {
    let local = retired_unrefreshed(verb)?;
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(envelope.code, ResultCode::ItemNotFound);
    assert!(envelope.data.is_none());
    Ok(())
}

/// A ticket's short code, as the index holds it, is shown.
fn prepare_slug() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let local = Local::holding(verb)?;
    let path = format!(".manyhands/tickets/{ITEM}/ticket.md");
    let worktree = verb.worktree(&local.root);
    let source = fixed(std::fs::read_to_string(worktree.join(&path)))?;
    let slugged = source.replacen("---\n", "---\nslug: mh-vh-k9x2b\n", 1);
    commit_in(&worktree, verb.branch(), &path, slugged.as_bytes())?;
    let refreshed = called(
        &local.service,
        SECOND,
        None,
        Mutation::IndexRefresh(IndexRefreshInput {
            root: local.root.clone(),
        }),
    );
    assert_eq!(refreshed.code, ResultCode::Ok);
    let envelope = prepared(&local.service, verb, &local.root, ITEM);
    let preview = envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .ok_or(FixtureError)?;
    let PreviewDetailsDto::Lifecycle(details) = &preview.details else {
        return Err(FixtureError);
    };
    assert_eq!(details.slug.as_deref(), Some("mh-vh-k9x2b"));
    Ok(())
}

/// An ID no item holds, as `item republish` answers it.
fn prepare_unknown_id(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::empty()?;
    let envelope = prepared(&local.service, verb, &local.root, UNKNOWN);
    assert_eq!(envelope.code, ResultCode::ItemNotFound);
    assert!(envelope.data.is_none());
    if verb == Verb::Close {
        golden_at(&local.root, "ticket_close_item_not_found", None, &envelope);
    }
    Ok(())
}

/// The other verb's item is not this verb's to act on.
fn prepare_wrong_kind(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb.other())?;
    let envelope = prepared(&local.service, verb, &local.root, verb.other().id());
    assert_eq!(envelope.code, ResultCode::ItemNotFound);
    assert!(envelope.data.is_none());
    Ok(())
}

fn prepare_not_enabled(verb: Verb) -> Result<(), FixtureError> {
    let directory = fixed(tempfile::tempdir())?;
    let root = directory.path().join("never");
    initialized(&root)?;
    let service = fixed(RepositoryService::open_at(&directory.path().join("data")))?;
    let envelope = prepared(&service, verb, &root, verb.id());
    assert_eq!(envelope.code, ResultCode::RepositoryNotEnabled);
    Ok(())
}

fn prepare_not_registered(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let other = fixed(RepositoryService::open_at(
        &local.directory.path().join("other-data"),
    ))?;
    let envelope = prepared(&other, verb, &local.root, verb.id());
    assert_eq!(envelope.code, ResultCode::RepositoryNotRegistered);
    Ok(())
}

/// `[IdentityRequired]` alone: nothing but an identity stands in the way.
fn prepare_identity_required() -> Result<(), FixtureError> {
    let local = Local::holding(Verb::Close)?;
    forget_identity(&local.repo()?)?;
    let envelope = prepared(&local.service, Verb::Close, &local.root, ITEM);
    assert_eq!(envelope.code, ResultCode::IdentityRequired);
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::IdentityRequired]);
    assert_eq!(
        prepare_actions(&envelope),
        [RecoveryActionKind::RepoIdentitySet]
    );
    golden_at(
        &local.root,
        "ticket_close_identity_required",
        Some(BLOCKED),
        &envelope,
    );
    Ok(())
}

/// `[AlreadyClosed]`: the verb's own earlier closure.
fn prepare_already_closed() -> Result<(), FixtureError> {
    let local = Local::holding(Verb::Close)?;
    let confirmation = confirmation_of(&prepared(&local.service, Verb::Close, &local.root, ITEM));
    let done = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        Verb::Close.mutation(&local.root, ITEM),
    );
    assert_eq!(done.code, ResultCode::Ok);
    let envelope = prepared(&local.service, Verb::Close, &local.root, ITEM);
    assert_eq!(envelope.code, ResultCode::TicketClosed);
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::AlreadyClosed]);
    golden_at(
        &local.root,
        "ticket_close_ticket_closed",
        Some(BLOCKED),
        &envelope,
    );
    Ok(())
}

// Confirm.

/// What the preview showed has changed before the request is accepted:
/// refused with no record, and a new preview names what stands in the way.
fn stale_at_confirm(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let main = fixed(local.repo()?.refname_to_id(MAIN))?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    dirty_primary(&local.root)?;
    let envelope = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(envelope.code, ResultCode::ExternalChange);
    assert_eq!(actions(&envelope), [RecoveryActionKind::RequestPrepare]);
    recovery_golden(verb, &local.root, "external_change", &envelope);
    assert!(
        local
            .service
            .request_record(request(FIRST))
            .unwrap()
            .is_none()
    );
    assert_eq!(fixed(local.repo()?.refname_to_id(MAIN))?, main);
    let again = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(blockers_of(&again), [LifecycleBlocker::PrimaryDirty]);
    Ok(())
}

/// R-22: an identity removed since the preview is the one thing that stands
/// in the way, and the answer says so, with no record and no domain call.
fn identity_removed_after_prepare() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    let main = fixed(repo.refname_to_id(MAIN))?;
    let tip = fixed(repo.refname_to_id(verb.branch()))?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, ITEM));
    forget_identity(&repo)?;
    let envelope = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, ITEM),
    );
    assert_eq!(envelope.code, ResultCode::IdentityRequired);
    assert_eq!(actions(&envelope), [RecoveryActionKind::RepoIdentitySet]);
    assert_eq!(
        lifecycle_of(&envelope).ok_or(FixtureError)?.blockers,
        [LifecycleBlocker::IdentityRequired]
    );
    assert!(
        local
            .service
            .request_record(request(FIRST))
            .unwrap()
            .is_none()
    );
    let parents: i64 = fixed(local.db()?.query_row(
        "SELECT COUNT(*) FROM ticket_closures",
        [],
        |row| row.get(0),
    ))?;
    assert_eq!(parents, 0);
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, main);
    assert_eq!(fixed(repo.refname_to_id(verb.branch()))?, tip);
    Ok(())
}

// A first run.

/// Everything done: merged, published, the remote branch deleted and the
/// context retired. The result is final.
fn published(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    let envelope = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(envelope.code, ResultCode::Ok, "{:?}", envelope.data);
    assert_eq!(envelope.outcome, Outcome::Success);
    assert_eq!(envelope.recovery, []);
    assert_eq!(envelope.effects.discovery, DiscoveryEffect::Current);
    assert_eq!(envelope.effects.publication, PublicationEffect::Published);
    assert_eq!(envelope.effects.integration, IntegrationEffect::Complete);
    assert_eq!(envelope.effects.cleanup, CleanupEffect::Complete);
    let data = lifecycle_of(&envelope).ok_or(FixtureError)?;
    let merged = fixed(w.repo()?.refname_to_id(MAIN))?;
    assert_eq!(data.item_id, verb.id());
    assert_eq!(data.integration, Some(LifecycleIntegrationKind::Merged));
    assert_eq!(data.integration_oid, Some(merged.to_string()));
    assert_eq!(data.publication, Some(LifecyclePublicationState::Published));
    assert_eq!(data.publication_oid, Some(merged.to_string()));
    assert_eq!(data.publication_pending, None);
    assert_eq!(data.cleanup, Some(LifecycleCleanupState::Complete));
    assert_eq!(data.cleanup_pending, None);
    assert_eq!(data.blockers, []);
    match verb {
        Verb::Promote => {
            assert_eq!(data.recording, None);
            assert_eq!(data.checkpoint_oid, None);
            assert_eq!(envelope.effects.checkpoint, CheckpointEffect::NotRequested);
        }
        Verb::Close => {
            assert_eq!(data.recording, Some(LifecycleRecording::Record));
            assert!(data.checkpoint_oid.is_some());
            assert_eq!(envelope.effects.checkpoint, CheckpointEffect::Committed);
        }
    }
    assert_eq!(fixed(w.bare()?.refname_to_id(MAIN))?, merged);
    assert!(w.bare()?.refname_to_id(verb.branch()).is_err());
    assert!(w.repo()?.refname_to_id(verb.branch()).is_err());
    let record = record(&w, FIRST).ok_or(FixtureError)?;
    assert_eq!(record.state, RequestState::Finished);
    golden_at(
        &w.root,
        &format!("{}_ok", verb.golden()),
        Some(MUTATION),
        &envelope,
    );
    Ok(())
}

/// No publication remote: `ok`, with the publication pending, and final.
fn local_only(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let preview = prepared(&local.service, verb, &local.root, verb.id());
    let details = preview
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .ok_or(FixtureError)?;
    let effects: Vec<PreviewEffect> = details.effects.iter().map(|effect| effect.effect).collect();
    assert!(!effects.contains(&PreviewEffect::ContextSynchronized));
    assert!(!effects.contains(&PreviewEffect::PrimaryPublished));
    assert!(!effects.contains(&PreviewEffect::RemoteBranchDeleted));
    let PreviewDetailsDto::Lifecycle(shown) = &details.details else {
        return Err(FixtureError);
    };
    assert_eq!(shown.remote, None);
    assert_eq!(
        shown.publication,
        LifecyclePlannedPublication::PendingNoRemote
    );
    let confirmation = confirmation_of(&preview);
    let envelope = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(envelope.code, ResultCode::Ok, "{:?}", envelope.data);
    assert_eq!(envelope.outcome, Outcome::Success);
    assert_eq!(envelope.failure_class(), None);
    assert_eq!(envelope.recovery, []);
    assert_eq!(envelope.effects.publication, PublicationEffect::Pending);
    assert_eq!(envelope.effects.integration, IntegrationEffect::Complete);
    assert_eq!(envelope.effects.cleanup, CleanupEffect::Complete);
    let data = lifecycle_of(&envelope).ok_or(FixtureError)?;
    assert_eq!(data.publication, Some(LifecyclePublicationState::Pending));
    assert_eq!(
        data.publication_pending,
        Some(LifecyclePublicationPendingReason::NoPublicationRemote)
    );
    assert_eq!(data.publication_oid, None);
    let repo = local.repo()?;
    assert_eq!(
        data.integration_oid,
        Some(fixed(repo.refname_to_id(MAIN))?.to_string())
    );
    assert!(repo.refname_to_id(verb.branch()).is_err());
    assert!(!verb.worktree(&local.root).exists());
    let held = local
        .service
        .request_record(request(FIRST))
        .unwrap()
        .ok_or(FixtureError)?;
    assert_eq!(held.state, RequestState::Finished);
    golden_at(
        &local.root,
        &format!("{}_local_only", verb.golden()),
        Some(MUTATION),
        &envelope,
    );
    Ok(())
}

/// A context primary already holds, on a primary the remote already holds:
/// the run is cleanup, and `ok`.
fn already_current(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    if verb == Verb::Close {
        // A closure already recorded on the branch.
        let path = format!(".manyhands/tickets/{ITEM}/ticket.md");
        let worktree = verb.worktree(&w.root);
        let source = fixed(std::fs::read_to_string(worktree.join(&path)))?;
        let closed = source.replacen(
            "---\n",
            "---\nclosed_at: 2027-01-15T08:00:00Z\nclosed_by: Fixture <fixture@example.invalid>\n",
            1,
        );
        commit_in(&worktree, verb.branch(), &path, closed.as_bytes())?;
    }
    let repo = w.repo()?;
    let tip = fast_forward_primary(&repo, verb)?;
    push_peer(&repo, &w.server, MAIN)?;
    fixed(w.sync(w.primary()))?;
    let pushes = accepted(&w.server);
    let envelope = prepared(&w.service, verb, &w.root, verb.id());
    let PreviewDetailsDto::Lifecycle(shown) = &envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .ok_or(FixtureError)?
        .details
    else {
        return Err(FixtureError);
    };
    assert_eq!(
        shown.integration,
        LifecyclePlannedIntegration::AlreadyContained
    );
    if verb == Verb::Close {
        assert_eq!(
            shown.closure.as_ref().map(|closure| closure.recording),
            Some(LifecycleRecording::Existing)
        );
    }
    let confirmation = confirmation_of(&envelope);
    let done = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.publication, PublicationEffect::Current);
    assert_eq!(done.effects.integration, IntegrationEffect::Complete);
    assert_eq!(done.effects.cleanup, CleanupEffect::Complete);
    let data = lifecycle_of(&done).ok_or(FixtureError)?;
    assert_eq!(
        data.integration,
        Some(LifecycleIntegrationKind::AlreadyContained)
    );
    assert_eq!(
        data.publication,
        Some(LifecyclePublicationState::AlreadyCurrent)
    );
    assert_eq!(data.publication_oid, Some(tip.to_string()));
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, tip);
    assert_eq!(accepted(&w.server), pushes);
    assert_eq!(
        record(&w, FIRST).ok_or(FixtureError)?.state,
        RequestState::Finished
    );
    if verb == Verb::Close {
        assert_eq!(data.recording, Some(LifecycleRecording::Existing));
        assert_eq!(data.checkpoint_oid, None);
        assert_eq!(done.effects.checkpoint, CheckpointEffect::NotRequested);
        golden_at(
            &w.root,
            "ticket_close_already_current",
            Some(MUTATION),
            &done,
        );
    }
    Ok(())
}

/// The remote refuses primary: merged here and not published, so `partial`
/// with `push_rejected`, the request left for the same request to continue.
fn publication_rejected(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    w.server.reject_primary_updates(true)?;
    let envelope = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(
        envelope.code,
        ResultCode::PushRejected,
        "{:?}",
        envelope.data
    );
    assert_eq!(envelope.outcome, Outcome::Partial);
    assert_eq!(actions(&envelope)[0], RecoveryActionKind::RequestRetry);
    assert_eq!(envelope.effects.integration, IntegrationEffect::Complete);
    assert_eq!(envelope.effects.publication, PublicationEffect::Pending);
    assert_eq!(envelope.effects.cleanup, CleanupEffect::Pending);
    let data = lifecycle_of(&envelope).ok_or(FixtureError)?;
    assert_eq!(
        data.publication_pending,
        Some(LifecyclePublicationPendingReason::Rejected)
    );
    assert_eq!(
        data.cleanup_pending,
        Some(LifecycleCleanupPendingReason::AwaitingPublication)
    );
    assert_eq!(
        record(&w, FIRST).ok_or(FixtureError)?.state,
        RequestState::Accepted
    );
    golden_at(
        &w.root,
        &format!("{}_push_rejected", verb.golden()),
        Some(MUTATION),
        &envelope,
    );
    Ok(())
}

/// A blocker that appears once the request is accepted is the domain's to
/// refuse, as a prepare answers it. The refusal is final: its record holds
/// the blockers, and a replay gives them back.
fn blocked_at_run(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let main = fixed(local.repo()?.refname_to_id(MAIN))?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let root = local.root.clone();
    local
        .service
        .set_request_hook_for_testing(move || dirty_primary(&root).expect("a dirty primary"));
    let envelope = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(envelope.code, ResultCode::RecoveryRequired);
    assert_eq!(
        lifecycle_of(&envelope).ok_or(FixtureError)?.blockers,
        [LifecycleBlocker::PrimaryDirty]
    );
    assert_eq!(fixed(local.repo()?.refname_to_id(MAIN))?, main);
    let held = local
        .service
        .request_record(request(FIRST))
        .unwrap()
        .ok_or(FixtureError)?;
    assert_eq!(held.state, RequestState::Finished);
    let replayed = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(replayed.data, envelope.data);
    assert_eq!(replayed.code, envelope.code);
    golden_at(
        &local.root,
        &format!("{}_blocked_at_run", verb.golden()),
        Some(MUTATION),
        &envelope,
    );
    Ok(())
}

// Re-entry, standing and answers.

/// A clock a row moves past a confirmation's ten minutes.
pub(super) struct RowClock(AtomicI64);

impl RowClock {
    pub(super) fn now() -> Arc<Self> {
        Arc::new(Self(AtomicI64::new(
            OffsetDateTime::now_utc().unix_timestamp(),
        )))
    }

    pub(super) fn past_ten_minutes(&self) {
        self.0.fetch_add(3600, Ordering::SeqCst);
    }
}

impl Clock for RowClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

/// The request `id`, resent with what its record holds.
pub(super) fn resent(
    service: &RepositoryService,
    id: &str,
    verb: Verb,
    root: &Path,
) -> Envelope<MutationDataDto> {
    called(service, id, None, verb.mutation(root, verb.id()))
}

/// A preview, then the request stopped by `point`, on a remote world.
pub(super) fn stopped_at(
    w: &mut World,
    verb: Verb,
    point: FailurePoint,
) -> Result<(String, Envelope<MutationDataDto>), FixtureError> {
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    let failing = failing_service(&w.data(), point)?;
    let envelope = called(
        &failing,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    w.service = clean_service(&w.data())?;
    Ok((confirmation, envelope))
}

pub(super) fn local_state(local: &Local, id: &str) -> Option<RequestState> {
    local
        .service
        .request_record(request(id))
        .unwrap()
        .map(|record| record.state)
}

pub(super) fn parents(db: &rusqlite::Connection, verb: Verb) -> Result<i64, FixtureError> {
    fixed(db.query_row(
        &format!("SELECT COUNT(*) FROM {}", table(verb)),
        [],
        |row| row.get(0),
    ))
}

fn other_verb_mutation(verb: Verb, root: &Path) -> Mutation {
    verb.mutation(root, UNKNOWN)
}

/// A commit on the verb's context, which changes what a preview shows.
pub(super) fn edit_context(verb: Verb, root: &Path) -> Result<git2::Oid, FixtureError> {
    commit_in(
        &verb.worktree(root),
        verb.branch(),
        "edited-context.txt",
        b"edited\n",
    )
}

pub(super) fn poll(w: &World) -> Result<(), FixtureError> {
    fixed(w.service.poll_publication_remote(
        PollPublicationRemoteRequest {
            root: w.root.clone(),
            operation_id: OperationId::new(),
            invocation: RemotePollInvocation::Explicit,
            approval: None,
            restart: false,
        },
        &mut SessionCredentials::new(Provider),
    ))?;
    Ok(())
}

/// A peer publishes a commit on primary, and this clone's poll moves its own.
fn peer_advances_primary(w: &World) -> Result<git2::Oid, FixtureError> {
    let advanced = advance(&w.peer, MAIN, "peer-primary")?;
    push_peer(&w.peer, &w.server, MAIN)?;
    poll(w)?;
    Ok(advanced)
}

/// The registry is lost and rebuilt, as a corrupt cache is: its publication
/// history is unknown, and its key and host pin are chosen again.
fn lose_registry(w: &mut World) -> Result<(), FixtureError> {
    for entry in fixed(std::fs::read_dir(w.data()))? {
        let path = fixed(entry)?.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(REGISTRY_FILE))
        {
            fixed(std::fs::remove_file(path))?;
        }
    }
    fixed(std::fs::write(
        w.data().join(REGISTRY_FILE),
        b"lost registry",
    ))?;
    w.service = clean_service(&w.data())?;
    fixed(w.service.rebuild_repository(RebuildRepositoryRequest {
        root: w.root.clone(),
        operation_id: OperationId::new(),
    }))?;
    let RegisterSharedKeyOutcome::Registered(key) =
        fixed(w.service.register_shared_key(RegisterSharedKeyRequest {
            label: "acceptance-selected".into(),
            ownership: SharedKeyOwnership::Imported,
            private_key_path: w.server.client_key_path().into(),
            public_key_path: None,
        }))?
    else {
        return Err(FixtureError);
    };
    fixed(w.service.select_shared_key(key.id))?;
    trust(w)?;
    poll(w)
}

fn preview_details(
    envelope: &Envelope<PrepareDataDto>,
) -> Result<&LifecyclePreviewDto, FixtureError> {
    match &envelope
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .ok_or(FixtureError)?
        .details
    {
        PreviewDetailsDto::Lifecycle(details) => Ok(details),
        _ => Err(FixtureError),
    }
}

// The re-entry table: no parent record.

/// A local request stopped between its acceptance and its record.
fn accepted_with_no_parent(
    verb: Verb,
) -> Result<(Local, String, Envelope<MutationDataDto>), FixtureError> {
    let mut local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let failing = failing_service(&local_data(&local), FailurePoint::BeforeRequestDomainCall)?;
    let envelope = called(
        &failing,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    local.service = clean_service(&local_data(&local))?;
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    assert_eq!(parents(&local.db()?, verb)?, 0);
    Ok((local, confirmation, envelope))
}

/// What was previewed is still there: it runs as a first call.
fn crash_before_record(verb: Verb) -> Result<(), FixtureError> {
    let (local, _, _) = accepted_with_no_parent(verb)?;
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.integration, IntegrationEffect::Complete);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Finished));
    assert_eq!(merges_on_primary(&local.repo()?)?, 1);
    Ok(())
}

/// What was previewed has moved: `external_change`, and the record is deleted.
fn crash_before_record_stale(verb: Verb) -> Result<(), FixtureError> {
    let (local, _, _) = accepted_with_no_parent(verb)?;
    edit_context(verb, &local.root)?;
    let refused = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(refused.code, ResultCode::ExternalChange);
    assert_eq!(actions(&refused), [RecoveryActionKind::RequestPrepare]);
    assert_eq!(local_state(&local, FIRST), None);
    assert_eq!(parents(&local.db()?, verb)?, 0);
    Ok(())
}

/// A preview now blocked answers as a prepare does, and the record is deleted.
fn crash_before_record_blocked(verb: Verb) -> Result<(), FixtureError> {
    let (local, _, _) = accepted_with_no_parent(verb)?;
    dirty_primary(&local.root)?;
    let refused = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(refused.code, ResultCode::RecoveryRequired);
    assert_eq!(refused.outcome, Outcome::Blocked);
    assert_eq!(actions(&refused), [RecoveryActionKind::RepoInspect]);
    assert_eq!(
        lifecycle_of(&refused).ok_or(FixtureError)?.blockers,
        [LifecycleBlocker::PrimaryDirty]
    );
    assert_eq!(local_state(&local, FIRST), None);
    assert_eq!(parents(&local.db()?, verb)?, 0);
    Ok(())
}

/// A kept record's consent is the request's, however old: it runs.
fn crash_before_record_past_ten_minutes(verb: Verb) -> Result<(), FixtureError> {
    let (local, _, _) = accepted_with_no_parent(verb)?;
    let clock = RowClock::now();
    clock.past_ten_minutes();
    let later = clean_service(&local_data(&local))?.with_clock_for_testing(clock);
    let done = resent(&later, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Finished));
    Ok(())
}

/// A deleted record's resend is a new request: its confirmation is released,
/// and past ten minutes it has expired.
fn deleted_record_past_ten_minutes(verb: Verb) -> Result<(), FixtureError> {
    let (local, confirmation, _) = accepted_with_no_parent(verb)?;
    edit_context(verb, &local.root)?;
    let refused = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(refused.code, ResultCode::ExternalChange);
    assert_eq!(local_state(&local, FIRST), None);
    let clock = RowClock::now();
    clock.past_ten_minutes();
    let later = clean_service(&local_data(&local))?.with_clock_for_testing(clock);
    let expired = called(
        &later,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(expired.code, ResultCode::ConfirmationExpired);
    assert_eq!(actions(&expired), [RecoveryActionKind::RequestPrepare]);
    Ok(())
}

/// A confirmation no request has accepted lasts ten minutes.
fn expired_confirmation(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let main = fixed(local.repo()?.refname_to_id(MAIN))?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let clock = RowClock::now();
    clock.past_ten_minutes();
    let later = clean_service(&local_data(&local))?.with_clock_for_testing(clock);
    let expired = called(
        &later,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(expired.code, ResultCode::ConfirmationExpired);
    recovery_golden(verb, &local.root, "confirmation_expired", &expired);
    assert_eq!(local_state(&local, FIRST), None);
    assert_eq!(fixed(local.repo()?.refname_to_id(MAIN))?, main);
    Ok(())
}

// The re-entry table: a parent record.

/// A stop before any durable effect leaves the record, and the same request
/// goes on with nothing compared.
fn unfinished_continues(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    let (_, stopped) = stopped_at(&mut w, verb, FailurePoint::AfterContextSync)?;
    assert_eq!(stopped.code, ResultCode::InternalError);
    // The context's push has landed, so the stop is partial, whatever stopped
    // it, with nothing yet on primary.
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(stopped.effects.publication, PublicationEffect::Published);
    assert_eq!(stopped.effects.integration, IntegrationEffect::NotRequested);
    assert_eq!(actions(&stopped)[0], RecoveryActionKind::RequestRetry);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    assert_eq!(parents(&w.db()?, verb)?, 1);
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.operation_id, stopped.operation_id);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Finished));
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    Ok(())
}

/// An `Owed` request's consent stands however old it is.
fn kept_record_past_ten_minutes(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterContextSync)?;
    let clock = RowClock::now();
    clock.past_ten_minutes();
    let later = clean_service(&w.data())?.with_clock_for_testing(clock);
    let done = resent(&later, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Finished));
    Ok(())
}

/// A stop in cleanup, and what the parent shows of it to the same ID sent
/// for another item: `recorded_effects`, read past integration.
fn stopped_past_integration(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    let (_, stopped) = stopped_at(&mut w, verb, FailurePoint::BeforeRemoteDeletion)?;
    assert_eq!(stopped.code, ResultCode::RecoveryRequired);
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(
        actions(&stopped),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    let main = fixed(w.repo()?.refname_to_id(MAIN))?;
    let mismatch = called(&w.service, FIRST, None, other_verb_mutation(verb, &w.root));
    assert_eq!(mismatch.code, ResultCode::RequestMismatch);
    assert_eq!(mismatch.outcome, Outcome::Partial);
    assert_eq!(mismatch.effects.integration, IntegrationEffect::Complete);
    assert_eq!(mismatch.effects.publication, PublicationEffect::Published);
    assert_eq!(mismatch.effects.cleanup, CleanupEffect::Pending);
    assert_eq!(mismatch.effects.commit_oid, Some(main.to_string()));
    if verb == Verb::Close {
        assert_eq!(mismatch.effects.checkpoint, CheckpointEffect::Committed);
    }
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, main);
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    Ok(())
}

/// A complete parent whose result was lost: the domain gives its stored
/// outcome, with no transport.
fn complete_with_record_accepted(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    let (_, lost) = stopped_at(&mut w, verb, FailurePoint::BeforeRequestSettlement)?;
    assert_eq!(
        state_of(&w, FIRST),
        Some(RequestState::Accepted),
        "{lost:?}"
    );
    let pushes = accepted(&w.server);
    let connections = connections(&w);
    let main = fixed(w.repo()?.refname_to_id(MAIN))?;
    let mismatch = called(&w.service, FIRST, None, other_verb_mutation(verb, &w.root));
    assert_eq!(mismatch.effects.cleanup, CleanupEffect::Complete);
    assert_eq!(mismatch.effects.publication, PublicationEffect::Published);
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.integration, IntegrationEffect::Complete);
    assert_eq!(done.effects.publication, PublicationEffect::Published);
    assert_eq!(accepted(&w.server), pushes);
    assert_eq!(super::connections(&w), connections);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, main);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Finished));
    Ok(())
}

/// A parent a refusal ended, whose result was lost: the stored refusal, final,
/// whatever has been put right since.
fn refused_with_record_accepted(verb: Verb) -> Result<(), FixtureError> {
    let mut local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let failing = failing_service(&local_data(&local), FailurePoint::BeforeRequestSettlement)?;
    let root = local.root.clone();
    failing.set_request_hook_for_testing(move || dirty_primary(&root).expect("a dirty primary"));
    called(
        &failing,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    local.service = clean_service(&local_data(&local))?;
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    fixed(std::fs::remove_file(local.root.join("dirty-primary.txt")))?;
    let refused = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(refused.code, ResultCode::RecoveryRequired);
    assert_eq!(
        lifecycle_of(&refused).ok_or(FixtureError)?.blockers,
        [LifecycleBlocker::PrimaryDirty]
    );
    assert_eq!(actions(&refused), [RecoveryActionKind::RepoInspect]);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Finished));
    Ok(())
}

/// What the request consented to moved before its record began: the record
/// ends with the consent's refusal, which a new preview answers.
fn consent_refused_at_run(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let root = local.root.clone();
    local.service.set_request_hook_for_testing(move || {
        edit_context(verb, &root).expect("an edited context");
    });
    let refused = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(refused.code, ResultCode::ExternalChange);
    assert_eq!(refused.outcome, Outcome::Blocked);
    assert_eq!(actions(&refused), [RecoveryActionKind::RequestPrepare]);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Finished));
    let replayed = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(replayed.code, refused.code);
    Ok(())
}

/// Review Focus 1: cleanup stopped on a supersedable reason; a new request
/// replaces the old, whose request then answers `request_mismatch` for good.
fn superseded(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterPublication)?;
    let first_merge = fixed(w.repo()?.refname_to_id(MAIN))?;
    let untracked = verb.worktree(&w.root).join("untracked.txt");
    fixed(std::fs::write(&untracked, b"the owner's\n"))?;
    let changed = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(
        changed.code,
        ResultCode::RecoveryRequired,
        "{:?}",
        changed.data
    );
    assert_eq!(changed.outcome, Outcome::Partial);
    assert_eq!(
        actions(&changed),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    assert_eq!(
        lifecycle_of(&changed).ok_or(FixtureError)?.cleanup_pending,
        Some(LifecycleCleanupPendingReason::ContextChanged)
    );
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    // The owner's file moves on, and a poll observes the published primary:
    // the push itself does not advance the tracking reference.
    fixed(std::fs::remove_file(&untracked))?;
    poll(&w)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    let replaced = called(
        &w.service,
        SECOND,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(replaced.code, ResultCode::Ok, "{:?}", replaced.data);
    let old = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(old.code, ResultCode::RequestMismatch);
    assert_eq!(old.recovery, []);
    assert_eq!(old.outcome, Outcome::Partial, "its integration stands");
    assert_eq!(old.effects.commit_oid, Some(first_merge.to_string()));
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Finished));
    let again = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(again.code, ResultCode::RequestMismatch);
    assert_eq!(again.effects, old.effects);
    golden_at(
        &w.root,
        &format!("{}_superseded", verb.golden()),
        None,
        &old,
    );
    Ok(())
}

/// Ignored files in the worktree do not stop cleanup: the same request that
/// was stopped after publication finishes, and the worktree goes with them.
fn cleanup_ignored_files(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterPublication)?;
    fixed(std::fs::write(
        w.root.join(".git/info/exclude"),
        b"fixture-ignored\n",
    ))?;
    let worktree = verb.worktree(&w.root);
    fixed(std::fs::write(
        worktree.join("fixture-ignored"),
        b"ignored\n",
    ))?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert!(!worktree.exists());
    Ok(())
}

/// Primary moved under a synchronized context: the parent stays unfinished,
/// and the same request starts again from the context.
fn primary_advanced(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    let (_, stopped) = stopped_at(&mut w, verb, FailurePoint::AfterContextSync)?;
    let advanced = peer_advances_primary(&w)?;
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, advanced);
    let moved = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(moved.code, ResultCode::ExternalChange, "{:?}", moved.data);
    assert_eq!(moved.outcome, Outcome::Blocked);
    assert_eq!(
        actions(&moved),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    assert_eq!(moved.operation_id, stopped.operation_id);
    recovery_golden(verb, &w.root, "primary_advanced", &moved);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.operation_id, stopped.operation_id);
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    Ok(())
}

/// The remote refuses primary, and takes it once it no longer does. The
/// `discovery` a stop reports is what the index holds.
fn push_rejected_continues(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    w.server.reject_primary_updates(true)?;
    let stopped = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(stopped.code, ResultCode::PushRejected);
    let snapshot = fixed(w.service.repository_snapshot(&w.root))?;
    assert_eq!(
        stopped.effects.discovery == DiscoveryEffect::Pending,
        snapshot.refresh_required,
        "a stop's discovery is what the index holds"
    );
    let main = fixed(w.repo()?.refname_to_id(MAIN))?;
    let again = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(again.code, ResultCode::PushRejected);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    w.server.reject_primary_updates(false)?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.publication, PublicationEffect::Published);
    assert_eq!(done.effects.discovery, DiscoveryEffect::Current);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, main);
    assert_eq!(fixed(w.bare()?.refname_to_id(MAIN))?, main);
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    Ok(())
}

/// The remote refuses the context's deletion: published, cleanup pending.
fn deletion_rejected(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    fixed(w.sync(w.request(context_target(verb)?)))?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    w.server.reject_context_deletion(true)?;
    // The fixture's native refusal applies to the receiver's current branch.
    fixed(fixed(w.bare())?.set_head(verb.branch()))?;
    let stopped = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(stopped.code, ResultCode::PushRejected, "{:?}", stopped.data);
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(actions(&stopped), [RecoveryActionKind::RequestRetry]);
    assert_eq!(stopped.effects.publication, PublicationEffect::Published);
    assert_eq!(stopped.effects.cleanup, CleanupEffect::Pending);
    assert_eq!(
        lifecycle_of(&stopped).ok_or(FixtureError)?.cleanup_pending,
        Some(LifecycleCleanupPendingReason::RemoteDeletionRejected)
    );
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    golden_at(
        &w.root,
        &format!("{}_deletion_rejected", verb.golden()),
        Some(MUTATION),
        &stopped,
    );
    w.server.reject_context_deletion(false)?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert!(w.bare()?.refname_to_id(verb.branch()).is_err());
    Ok(())
}

/// Everything is done but the index: owed, and the same request finishes it.
fn index_pending(verb: Verb) -> Result<(), FixtureError> {
    let mut local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let failing = failing_service(&local_data(&local), FailurePoint::RefreshFailure)?;
    let pending = called(
        &failing,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    local.service = clean_service(&local_data(&local))?;
    assert_eq!(
        pending.code,
        ResultCode::DiscoveryPending,
        "{:?}",
        pending.data
    );
    assert_eq!(pending.outcome, Outcome::Partial);
    assert_eq!(actions(&pending), [RecoveryActionKind::RequestRetry]);
    assert_eq!(pending.effects.discovery, DiscoveryEffect::Pending);
    assert_eq!(pending.effects.cleanup, CleanupEffect::Complete);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    golden_at(
        &local.root,
        &format!("{}_discovery_pending", verb.golden()),
        Some(MUTATION),
        &pending,
    );
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.discovery, DiscoveryEffect::Current);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Finished));
    Ok(())
}

/// A new ID while another request's parent is unfinished: no parent of its
/// own, so its record is deleted and a new prepare is what follows. Since
/// decision 33 a prepare made once the parent stands is refused, so the new
/// ID's confirmation is one made before it began.
fn busy_with_no_parent(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    stopped_at(&mut w, verb, FailurePoint::AfterContextSync)?;
    let held = prepared(&w.service, verb, &w.root, verb.id());
    assert_eq!(held.code, ResultCode::RecoveryRequired, "{:?}", held.data);
    let busy = called(
        &w.service,
        SECOND,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(busy.code, ResultCode::Busy, "{:?}", busy.data);
    assert_eq!(busy.effects, Effects::not_requested());
    assert_eq!(actions(&busy), [RecoveryActionKind::RequestPrepare]);
    assert_eq!(state_of(&w, SECOND), None);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    assert_eq!(parents(&w.db()?, verb)?, 1);
    Ok(())
}

/// R-38: a pending local synchronization blocks a closure's prepare; a
/// promotion's domain refuses it at its start, its confirmation released.
fn local_sync_pending(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    if verb == Verb::Promote {
        Verb::Close.save(&local.service, &local.root)?;
    }
    let source = format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ITEM}\n\
         title: Primary\ntype: task\nstatus: open\n---\nBody of Primary.\n"
    );
    commit_in(
        &local.root,
        MAIN,
        &format!(".manyhands/tickets/{ITEM}/ticket.md"),
        source.as_bytes(),
    )?;
    let id: canonical::ItemId = fixed(ITEM.parse())?;
    let observed = fixed(local.service.observe_local_context_sync(
        &fixed(local.service.resolve_repository(&local.root))?,
        AuthoringKind::Ticket,
        &id,
    ))?;
    let stopped = local.service.execute(
        MutationCall {
            request_id: request(SECOND),
            confirmation: None,
            mutation: Mutation::LocalContextSync(LocalContextSyncInput {
                root: local.root.clone(),
                kind: AuthoringKind::Ticket,
                id,
                observation: observed.observation,
            }),
        },
        &mut SessionCredentials::new(Provider),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    assert_eq!(stopped.code, ResultCode::RecoveryRequired);
    let preview = prepared(&local.service, verb, &local.root, verb.id());
    match verb {
        Verb::Close => {
            assert_eq!(preview.code, ResultCode::RecoveryRequired);
            assert!(
                blockers_of(&preview).contains(&LifecycleBlocker::LocalOperationPending),
                "{:?}",
                blockers_of(&preview)
            );
        }
        Verb::Promote => {
            let confirmation = confirmation_of(&preview);
            let refused = called(
                &local.service,
                FIRST,
                Some(&confirmation),
                verb.mutation(&local.root, verb.id()),
            );
            assert_eq!(
                refused.code,
                ResultCode::RecoveryRequired,
                "{:?}",
                refused.data
            );
            assert_eq!(refused.outcome, Outcome::Blocked);
            assert_eq!(actions(&refused)[0], RecoveryActionKind::RepoInspect);
            assert_eq!(local_state(&local, FIRST), None);
            assert_eq!(parents(&local.db()?, verb)?, 0);
        }
    }
    Ok(())
}

/// A protected key with nobody to ask stops at the context's synchronization,
/// and the same request goes on with one.
fn unlock_stop(verb: Verb) -> Result<(), FixtureError> {
    let w = protected(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    let stopped = presenting_with(&w, FIRST, &confirmation, verb, NoPassphrase);
    assert_eq!(
        stopped.code,
        ResultCode::UnlockRequired,
        "{:?}",
        stopped.data
    );
    assert_eq!(stopped.outcome, Outcome::Blocked);
    assert_eq!(actions(&stopped)[0], RecoveryActionKind::RequestRetry);
    recovery_golden(verb, &w.root, "unlock_required", &stopped);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// `execute` with a provider of the row's own.
fn presenting_with(
    w: &World,
    id: &str,
    confirmation: &str,
    verb: Verb,
    provider: impl SessionCredentialProvider,
) -> Envelope<MutationDataDto> {
    w.service.execute(
        MutationCall {
            request_id: request(id),
            confirmation: Some(ConfirmationId::parse(confirmation).unwrap()),
            mutation: verb.mutation(&w.root, verb.id()),
        },
        &mut SessionCredentials::new(provider),
        &mut NoProgress,
        &CancellationToken::new(),
    )
}

/// A host presenting another key stops at the context's synchronization. The
/// approval is the owner's, and the same request then continues.
fn child_host_stop(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    w.server.rotate_host_key()?;
    let stopped = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(
        stopped.code,
        ResultCode::HostReplacementRequired,
        "{:?}",
        stopped.data
    );
    assert_eq!(
        actions(&stopped),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    recovery_golden(verb, &w.root, "host_replacement_required", &stopped);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    fixed(w.service.approve_host_pin_for_testing(
        &SshAuthority {
            host: "127.0.0.1".into(),
            port: w.server.address().port(),
        },
        &w.server.host_identity(),
    ))?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

fn child_transport_stop(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    w.server.disconnect_at(FixtureBoundary::Advertisement);
    let stopped = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    w.server.clear_fault();
    assert_eq!(
        stopped.code,
        ResultCode::TransportUnavailable,
        "{:?}",
        stopped.data
    );
    assert_ne!(stopped.outcome, Outcome::Partial);
    assert_eq!(actions(&stopped), [RecoveryActionKind::RequestRetry]);
    recovery_golden(verb, &w.root, "transport_unavailable", &stopped);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// The context's branch deleted at the remote, found by its synchronization:
/// the same request cannot get past it, so the cancellation that lets the
/// child go is offered (E-17, decision 18). `c5_cancel_walk_remote_branch_deleted`
/// walks it to a finish.
fn child_remote_branch_deleted(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    fixed(w.sync(w.request(context_target(verb)?)))?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    fixed(fixed(w.bare()?.find_reference(verb.branch()))?.delete())?;
    let stopped = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(
        stopped.code,
        ResultCode::RemoteBranchDeleted,
        "{:?}",
        stopped.data
    );
    let offered = [
        RecoveryActionKind::RequestCancel,
        RecoveryActionKind::RepoInspect,
    ];
    assert_eq!(actions(&stopped), offered);
    recovery_golden(verb, &w.root, "remote_branch_deleted", &stopped);
    // Both verbs name the item, which the CLI's route reads; a promotion has
    // no made-ready report.
    let data = lifecycle_of(&stopped).ok_or(FixtureError)?;
    assert_eq!(data.item_id, verb.id());
    if verb == Verb::Promote {
        assert_eq!(data.made_ready, None);
        assert_eq!(data.made_ready_state, None);
    }
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    assert_eq!(parents(&w.db()?, verb)?, 1);
    // The same request is refused the same way.
    let again = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(again.code, ResultCode::RemoteBranchDeleted);
    assert_eq!(actions(&again), offered);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    Ok(())
}

/// Publication's transport stop: partial, the same request first.
fn publication_transport(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterIntegrationRef)?;
    w.server.disconnect_at(FixtureBoundary::Advertisement);
    let stopped = resent(&w.service, FIRST, verb, &w.root);
    w.server.clear_fault();
    assert_eq!(
        stopped.code,
        ResultCode::TransportUnavailable,
        "{:?}",
        stopped.data
    );
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(actions(&stopped), [RecoveryActionKind::RequestRetry]);
    assert_eq!(
        lifecycle_of(&stopped)
            .ok_or(FixtureError)?
            .publication_pending,
        Some(LifecyclePublicationPendingReason::Transport)
    );
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    Ok(())
}

/// The deletion's transport stop, after publication.
fn deletion_transport(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterPublication)?;
    w.server.disconnect_at(FixtureBoundary::Advertisement);
    let stopped = resent(&w.service, FIRST, verb, &w.root);
    w.server.clear_fault();
    assert_eq!(
        stopped.code,
        ResultCode::TransportUnavailable,
        "{:?}",
        stopped.data
    );
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(actions(&stopped), [RecoveryActionKind::RequestRetry]);
    assert_eq!(
        lifecycle_of(&stopped).ok_or(FixtureError)?.cleanup_pending,
        Some(LifecycleCleanupPendingReason::RemoteDeletionTransport)
    );
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// The deletion's unlock stop: `unlock_required`, partial.
fn deletion_unlock(verb: Verb) -> Result<(), FixtureError> {
    let mut w = protected(verb)?;
    let (confirmation, _) = stopped_at(&mut w, verb, FailurePoint::AfterPublication)?;
    let stopped = presenting_with(&w, FIRST, &confirmation, verb, NoPassphrase);
    assert_eq!(
        stopped.code,
        ResultCode::UnlockRequired,
        "{:?}",
        stopped.data
    );
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(actions(&stopped), [RecoveryActionKind::RequestRetry]);
    assert_eq!(
        lifecycle_of(&stopped).ok_or(FixtureError)?.cleanup_pending,
        Some(LifecycleCleanupPendingReason::RemoteDeletionUnlock)
    );
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// The deletion's host stop. The category carries no authority, so the
/// repository is what is looked at after the same request.
fn deletion_host(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterPublication)?;
    w.server.rotate_host_key()?;
    let stopped = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(
        stopped.code,
        ResultCode::HostApprovalRequired,
        "{:?}",
        stopped.data
    );
    assert_eq!(stopped.outcome, Outcome::Partial);
    assert_eq!(
        actions(&stopped),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    assert_eq!(
        lifecycle_of(&stopped).ok_or(FixtureError)?.cleanup_pending,
        Some(LifecycleCleanupPendingReason::RemoteDeletionHost)
    );
    recovery_golden(verb, &w.root, "host_approval_required", &stopped);
    fixed(w.service.approve_host_pin_for_testing(
        &SshAuthority {
            host: "127.0.0.1".into(),
            port: w.server.address().port(),
        },
        &w.server.host_identity(),
    ))?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

// Cache loss.

/// The record went with the registry: the confirmation it held is not found.
fn cache_loss_request(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    let (confirmation, _) = stopped_at(&mut w, verb, FailurePoint::AfterContextSync)?;
    lose_registry(&mut w)?;
    let answer = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(answer.code, ResultCode::ConfirmationNotFound);
    assert_eq!(actions(&answer), [RecoveryActionKind::RequestPrepare]);
    recovery_golden(verb, &w.root, "confirmation_not_found", &answer);
    Ok(())
}

/// Integrated, then lost, with the remote branch present: a new prepare reads
/// Git and gives cleanup-only, and the first merge stands.
fn cache_loss_integrated(verb: Verb) -> Result<(), FixtureError> {
    cache_loss_after(verb, FailurePoint::AfterPublication, true)
}

/// The same, with the remote branch already gone.
fn cache_loss_remote_gone(verb: Verb) -> Result<(), FixtureError> {
    cache_loss_after(verb, FailurePoint::AfterRemoteDeletion, false)
}

/// The ticket's closure fields on primary or the context.
fn closure_fields(repo: &git2::Repository, reference: &str) -> Result<Vec<String>, FixtureError> {
    let tree = fixed(fixed(fixed(repo.find_reference(reference))?.peel_to_commit())?.tree())?;
    let entry = fixed(tree.get_path(Path::new(&format!(".manyhands/tickets/{ITEM}/ticket.md"))))?;
    let blob = fixed(repo.find_blob(entry.id()))?;
    Ok(String::from_utf8_lossy(blob.content())
        .lines()
        .filter(|line| line.starts_with("closed_at:") || line.starts_with("closed_by:"))
        .map(str::to_owned)
        .collect())
}

fn cache_loss_after(
    verb: Verb,
    point: FailurePoint,
    remote_branch: bool,
) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, point)?;
    let main = fixed(w.repo()?.refname_to_id(MAIN))?;
    let fields = match verb {
        Verb::Close => closure_fields(&w.repo()?, MAIN)?,
        Verb::Promote => Vec::new(),
    };
    assert_eq!(
        w.bare()?.refname_to_id(verb.branch()).is_ok(),
        remote_branch
    );
    if !remote_branch {
        // The setup's publication made the context's tracking ref (vh-ymjt9);
        // this row pins a context with no tracking record, as a cache loss
        // leaves it.
        let repo = w.repo()?;
        let tracking = context_tracking(verb);
        if let Ok(mut reference) = repo.find_reference(&tracking) {
            fixed(reference.delete())?;
        }
    }
    lose_registry(&mut w)?;
    let preview = prepared(&w.service, verb, &w.root, verb.id());
    let details = preview_details(&preview)?;
    assert_eq!(
        details.integration,
        LifecyclePlannedIntegration::AlreadyContained
    );
    assert_eq!(details.cleanup.remote_branch, remote_branch);
    if verb == Verb::Close {
        assert_eq!(
            details.closure.as_ref().map(|closure| closure.recording),
            Some(LifecycleRecording::Existing)
        );
    }
    let confirmation = confirmation_of(&preview);
    let done = called(
        &w.service,
        SECOND,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.cleanup, CleanupEffect::Complete);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, main);
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    if verb == Verb::Close {
        assert_eq!(closure_fields(&w.repo()?, MAIN)?, fields);
    }
    Ok(())
}

/// A written, unintegrated checkpoint, then lost: an existing closure, whose
/// `closed_at` and `closed_by` keep their first values.
fn cache_loss_checkpoint() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterClosureCheckpoint)?;
    let fields = closure_fields(&w.repo()?, verb.branch())?;
    assert_eq!(fields.len(), 2);
    lose_registry(&mut w)?;
    let preview = prepared(&w.service, verb, &w.root, verb.id());
    let details = preview_details(&preview)?;
    assert_eq!(
        details.closure.as_ref().map(|closure| closure.recording),
        Some(LifecycleRecording::Existing)
    );
    assert_eq!(
        details.integration,
        LifecyclePlannedIntegration::MergeCommit
    );
    let confirmation = confirmation_of(&preview);
    let done = called(
        &w.service,
        SECOND,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(closure_fields(&w.repo()?, MAIN)?, fields);
    Ok(())
}

// Closure's own rows.

/// A stop with a written checkpoint and no remote row keeps the record, and
/// the effects are the parent's to report.
fn stop_with_written_checkpoint() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let mut w = remote(verb)?;
    let (_, stopped) = stopped_at(&mut w, verb, FailurePoint::AfterClosureCheckpoint)?;
    assert_eq!(stopped.code, ResultCode::InternalError);
    assert_eq!(
        stopped.outcome,
        Outcome::Partial,
        "the checkpoint is durable"
    );
    assert_eq!(stopped.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(stopped.effects.integration, IntegrationEffect::NotRequested);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    let operation = stopped.operation_id.clone().ok_or(FixtureError)?;
    let rows: i64 = fixed(w.db()?.query_row(
        "SELECT COUNT(*) FROM remote_operation_records WHERE operation_ulid=?1",
        [&operation],
        |row| row.get(0),
    ))?;
    assert_eq!(rows, 0, "a parent with no journal row");
    let mismatch = called(&w.service, FIRST, None, other_verb_mutation(verb, &w.root));
    assert_eq!(mismatch.code, ResultCode::RequestMismatch);
    assert_eq!(mismatch.outcome, Outcome::Partial);
    assert_eq!(mismatch.effects.checkpoint, CheckpointEffect::Committed);
    let fields = closure_fields(&w.repo()?, verb.branch())?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.operation_id, Some(operation));
    assert_eq!(closure_fields(&w.repo()?, MAIN)?, fields);
    assert_eq!(merges_on_primary(&w.repo()?)?, 1);
    Ok(())
}

/// The peer's primary conflicts with a written checkpoint: nothing merges,
/// the record stands, and the data names the state.
fn refused_checkpoint_merge() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterClosureCheckpoint)?;
    let conflicting = fixed(w.peer.workdir().ok_or(FixtureError).map(Path::to_owned))?;
    commit_in(
        &conflicting,
        MAIN,
        &format!(".manyhands/tickets/{ITEM}/ticket.md"),
        b"conflicting\n",
    )?;
    push_peer(&w.peer, &w.server, MAIN)?;
    poll(&w)?;
    let main = fixed(w.repo()?.refname_to_id(MAIN))?;
    let refused = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(
        refused.code,
        ResultCode::RecoveryRequired,
        "{:?}",
        refused.data
    );
    assert_eq!(refused.outcome, Outcome::Partial);
    assert_eq!(refused.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(refused.effects.integration, IntegrationEffect::NotRequested);
    assert_eq!(
        actions(&refused),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    let data = lifecycle_of(&refused).ok_or(FixtureError)?;
    assert!(
        data.blockers
            .contains(&LifecycleBlocker::IntegrationConflict),
        "{:?}",
        data.blockers
    );
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, main);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    golden_at(
        &w.root,
        "ticket_close_checkpoint_merge_refused",
        Some(MUTATION),
        &refused,
    );
    Ok(())
}

/// A conflict the context's synchronization stops on, before any durable
/// effect: `recovery_required`, naming the state, with the record kept.
fn child_conflict() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    fixed(w.sync(w.context_request()))?;
    let path = format!(".manyhands/tickets/{ITEM}/ticket.md");
    let peer = fixed(w.peer.workdir().ok_or(FixtureError).map(Path::to_owned))?;
    let mut fetch = git2::FetchOptions::new();
    fetch.remote_callbacks(callbacks(&w.server));
    fixed(fixed(w.peer.find_remote("origin"))?.fetch(
        &[format!("+{0}:{0}", verb.branch())],
        Some(&mut fetch),
        None,
    ))?;
    commit_in(&peer, verb.branch(), &path, b"the peer's\n")?;
    push_peer(&w.peer, &w.server, verb.branch())?;
    let worktree = verb.worktree(&w.root);
    let source = fixed(std::fs::read_to_string(worktree.join(&path)))?;
    commit_in(
        &worktree,
        verb.branch(),
        &path,
        source.replacen("task", "bug", 1).as_bytes(),
    )?;
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    let stopped = called(
        &w.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(
        stopped.code,
        ResultCode::RecoveryRequired,
        "{:?}",
        stopped.data
    );
    assert_ne!(stopped.outcome, Outcome::Partial);
    assert_eq!(
        actions(&stopped)[..2],
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    let data = lifecycle_of(&stopped).ok_or(FixtureError)?;
    assert!(
        data.blockers.contains(&LifecycleBlocker::ConflictPending),
        "{:?}",
        data.blockers
    );
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    Ok(())
}

/// A comment whose publication is pending blocks a closure's prepare.
fn comment_publication_pending() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    w.server.disconnect_at(FixtureBoundary::Advertisement);
    let saved = fixed(w.service.submit_comment(
        PublishCommentRequest {
            comment: SubmitCommentRequest {
                target: AuthoringTarget {
                    root: w.root.clone(),
                    kind: AuthoringKind::Ticket,
                    item_id: fixed(ITEM.parse())?,
                    intent: ContextIntent::Edit,
                    operation_id: OperationId::new(),
                },
                comment_id: fixed("01CRZ3NDEKTSV4RRFFQ69G5FAV".parse())?,
                parent_id: None,
                body: "a comment\n".into(),
                expected_destination: ExpectedPathObservation::Missing,
            },
            approval: None,
            confirmed_identity: None,
        },
        &mut SessionCredentials::new(Provider),
    ))?;
    w.server.clear_fault();
    assert!(matches!(saved, CommentSubmissionOutcome::Saved { .. }));
    let preview = prepared(&w.service, verb, &w.root, verb.id());
    assert_eq!(preview.code, ResultCode::RecoveryRequired);
    assert_eq!(
        blockers_of(&preview),
        [LifecycleBlocker::CommentPublicationPending]
    );
    // The comment's interrupted synchronization is offered its resume, and
    // its abandon after it.
    assert_eq!(
        prepare_actions(&preview),
        [
            RecoveryActionKind::OperationResume,
            RecoveryActionKind::RepoInspect,
            RecoveryActionKind::OperationAbandon
        ]
    );
    let synchronization: String = fixed(
        fixed(rusqlite::Connection::open(w.data().join(REGISTRY_FILE)))?.query_row(
            "SELECT synchronization_ulid FROM comment_publication_bindings",
            [],
            |row| row.get(0),
        ),
    )?;
    for action in [&preview.recovery[0], &preview.recovery[2]] {
        assert_eq!(
            action.operation_id.as_deref(),
            Some(synchronization.as_str())
        );
    }
    Ok(())
}

// Rows a parent has moved under a stop.

/// A request stopped before its context's synchronization, on a local world.
pub(super) fn local_stopped_at(
    verb: Verb,
    point: FailurePoint,
) -> Result<(Local, Envelope<MutationDataDto>), FixtureError> {
    let mut local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let failing = failing_service(&local_data(&local), point)?;
    let stopped = called(
        &failing,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    local.service = clean_service(&local_data(&local))?;
    Ok((local, stopped))
}

/// R-27: a resend that finds the lease held by another call of the request, no
/// parent yet: the record is left under that call, and the same request goes on.
fn busy_lease_on_reentry(verb: Verb) -> Result<(), FixtureError> {
    let (local, _, _) = accepted_with_no_parent(verb)?;
    let held = fixed(RepositoryService::hold_lease_for_testing(
        &local.root,
        &local_data(&local),
        LeaseKind::Repository,
    ))?;
    let busy = resent(&local.service, FIRST, verb, &local.root);
    drop(held);
    assert_eq!(busy.code, ResultCode::Busy, "{:?}", busy.data);
    assert_eq!(actions(&busy), [RecoveryActionKind::RequestRetry]);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    assert_eq!(parents(&local.db()?, verb)?, 0);
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// R-25: stopped with its merge commit named and the ref not moved: no effect
/// yet, and one merge after the resend.
fn integrating_before_ref(verb: Verb) -> Result<(), FixtureError> {
    let (local, stopped) = local_stopped_at(verb, FailurePoint::BeforeIntegrationRef)?;
    assert_eq!(stopped.effects.integration, IntegrationEffect::NotRequested);
    let mismatch = called(
        &local.service,
        FIRST,
        None,
        other_verb_mutation(verb, &local.root),
    );
    assert_eq!(
        mismatch.effects.integration,
        IntegrationEffect::NotRequested
    );
    assert_eq!(mismatch.effects.commit_oid, None);
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(merges_on_primary(&local.repo()?)?, 1);
    Ok(())
}

/// R-25: a kill between the ref and the record: the step says `integrating`,
/// primary holds the merge, and the effect is reported. One merge.
fn integrating_after_ref(verb: Verb) -> Result<(), FixtureError> {
    let (local, _) = local_stopped_at(verb, FailurePoint::AfterIntegrationRef)?;
    let main = fixed(local.repo()?.refname_to_id(MAIN))?;
    assert_eq!(merges_on_primary(&local.repo()?)?, 1);
    let mismatch = called(
        &local.service,
        FIRST,
        None,
        other_verb_mutation(verb, &local.root),
    );
    assert_eq!(mismatch.outcome, Outcome::Partial);
    assert_eq!(mismatch.effects.integration, IntegrationEffect::Complete);
    assert_eq!(mismatch.effects.commit_oid, Some(main.to_string()));
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(fixed(local.repo()?.refname_to_id(MAIN))?, main);
    assert_eq!(merges_on_primary(&local.repo()?)?, 1);
    Ok(())
}

/// The registry's bytes, with its log written through.
fn registry_image(data: &Path) -> Vec<u8> {
    let db = rusqlite::Connection::open(data.join(REGISTRY_FILE)).expect("the registry");
    let _: i64 = db
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
        .expect("a checkpoint");
    drop(db);
    std::fs::read(data.join(REGISTRY_FILE)).expect("the registry's bytes")
}

/// Makes the verb's parent table unreadable, as a damaged registry would. A
/// rename rewrites what the schema check compares, so only the image restores.
fn hide_parents(data: &Path, verb: Verb) {
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .expect("the registry")
        .execute(
            &format!("ALTER TABLE {0} RENAME TO {0}_hidden", table(verb)),
            [],
        )
        .expect("a hidden table");
}

fn restore_registry(data: &Path, image: &[u8]) {
    registry_image(data);
    std::fs::write(data.join(REGISTRY_FILE), image).expect("the registry restored");
}

/// `row`'s `Err` arm: nothing can be said, so the record is left.
fn parent_unreadable_on_reentry(verb: Verb) -> Result<(), FixtureError> {
    let (local, _) = local_stopped_at(verb, FailurePoint::AfterConfirmed)?;
    let data = local_data(&local);
    let image = registry_image(&data);
    hide_parents(&data, verb);
    let answer = resent(&local.service, FIRST, verb, &local.root);
    assert_ne!(answer.code, ResultCode::Ok);
    assert_eq!(answer.effects, Effects::not_requested());
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    restore_registry(&data, &image);
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// `stopped()`'s `Err` arm: the parent becomes unreadable once `row` has read
/// it, and the call that fails on that cannot read what it left.
fn parent_unreadable_after_stop(verb: Verb) -> Result<(), FixtureError> {
    let (local, _) = local_stopped_at(verb, FailurePoint::AfterConfirmed)?;
    let data = local_data(&local);
    let image = registry_image(&data);
    let hidden = data.clone();
    local
        .service
        .set_request_hook_for_testing(move || hide_parents(&hidden, verb));
    let answer = resent(&local.service, FIRST, verb, &local.root);
    assert_ne!(answer.code, ResultCode::Ok);
    assert_eq!(answer.effects, Effects::not_requested());
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    restore_registry(&data, &image);
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// `recorded_effects`' `Err` arm: nothing is claimed.
fn parent_unreadable_on_mismatch(verb: Verb) -> Result<(), FixtureError> {
    let (local, _) = local_stopped_at(verb, FailurePoint::AfterIntegrationRef)?;
    let data = local_data(&local);
    hide_parents(&data, verb);
    let mismatch = called(
        &local.service,
        FIRST,
        None,
        other_verb_mutation(verb, &local.root),
    );
    assert_eq!(mismatch.code, ResultCode::RequestMismatch);
    assert_eq!(mismatch.effects, Effects::not_requested());
    Ok(())
}

/// A consent refusal whose result was lost: the stored refusal.
fn external_refusal_with_record_accepted(verb: Verb) -> Result<(), FixtureError> {
    let mut local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let failing = failing_service(&local_data(&local), FailurePoint::BeforeRequestSettlement)?;
    let root = local.root.clone();
    failing.set_request_hook_for_testing(move || {
        edit_context(verb, &root).expect("an edited context");
    });
    called(
        &failing,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    local.service = clean_service(&local_data(&local))?;
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    let refused = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(refused.code, ResultCode::ExternalChange);
    assert_eq!(actions(&refused), [RecoveryActionKind::RequestPrepare]);
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Finished));
    Ok(())
}

/// `busy` with a standing parent, before anything durable.
fn busy_with_a_standing_parent(verb: Verb) -> Result<(), FixtureError> {
    let (local, _) = local_stopped_at(verb, FailurePoint::AfterContextSync)?;
    let held = fixed(RepositoryService::hold_lease_for_testing(
        &local.root,
        &local_data(&local),
        LeaseKind::Repository,
    ))?;
    let busy = resent(&local.service, FIRST, verb, &local.root);
    drop(held);
    assert_eq!(busy.code, ResultCode::Busy, "{:?}", busy.data);
    assert_ne!(busy.outcome, Outcome::Partial);
    assert_eq!(actions(&busy), [RecoveryActionKind::RequestRetry]);
    if verb == Verb::Close {
        golden_at(
            &local.root,
            "ticket_close_busy",
            Some("busy_reason.schema.json"),
            &busy,
        );
    }
    assert_eq!(local_state(&local, FIRST), Some(RequestState::Accepted));
    let done = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// `busy` after a written checkpoint: exit 4's outcome.
fn busy_after_a_checkpoint() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let (local, _) = local_stopped_at(verb, FailurePoint::AfterClosureCheckpoint)?;
    let held = fixed(RepositoryService::hold_lease_for_testing(
        &local.root,
        &local_data(&local),
        LeaseKind::Repository,
    ))?;
    let busy = resent(&local.service, FIRST, verb, &local.root);
    drop(held);
    assert_eq!(busy.code, ResultCode::Busy, "{:?}", busy.data);
    assert_eq!(busy.outcome, Outcome::Partial);
    assert_eq!(busy.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(actions(&busy), [RecoveryActionKind::RequestRetry]);
    Ok(())
}

/// `poll_yielding` with a standing parent past integration: exit 4's outcome.
fn poll_yielding_past_integration(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterIntegrationRef)?;
    fixed(w.service.set_remote_polling(
        &w.root,
        true,
        false,
        PollingInterval::from_seconds(120).unwrap(),
    ))?;
    let second = clean_service(&w.data())?;
    let gate = w.server.hold_advertisement()?;
    let root = w.root.clone();
    let yielded = std::thread::scope(|scope| -> Result<_, FixtureError> {
        let worker = scope.spawn(|| {
            w.service.poll_publication_remote(
                PollPublicationRemoteRequest {
                    root,
                    operation_id: OperationId::new(),
                    invocation: RemotePollInvocation::Automatic,
                    approval: None,
                    restart: false,
                },
                &mut SessionCredentials::new(Provider),
            )
        });
        gate.wait_until_held()?;
        let yielded = resent(&second, FIRST, verb, &w.root);
        gate.release()?;
        let _ = fixed(worker.join())?;
        Ok(yielded)
    })?;
    assert_eq!(yielded.code, ResultCode::PollYielding, "{:?}", yielded.data);
    assert_eq!(yielded.outcome, Outcome::Partial);
    let reported = lifecycle_of(&yielded).ok_or(FixtureError)?;
    match verb {
        Verb::Promote => {
            assert_eq!(reported.made_ready, None);
            assert_eq!(reported.made_ready_state, None);
        }
        Verb::Close => {
            assert_eq!(reported.made_ready, Some(Vec::new()));
            assert_eq!(
                reported.made_ready_state,
                Some(LifecycleMadeReadyState::IndexPending)
            );
        }
    }
    assert_eq!(actions(&yielded), [RecoveryActionKind::RequestRetry]);
    recovery_golden(verb, &w.root, "poll_yielding", &yielded);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

/// `Interrupted` with no cancellation: the remote the record began with is no
/// longer the one configured. With it put back, the same request goes on.
fn interrupted_by_a_changed_remote(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterConfirmed)?;
    let path = w.root.join(".manyhands/config.toml");
    let source = fixed(std::fs::read_to_string(&path))?;
    fixed(std::fs::write(
        &path,
        source.replace("publication_remote = \"origin\"\n", ""),
    ))?;
    let stopped = resent(&w.service, FIRST, verb, &w.root);
    fixed(std::fs::write(&path, &source))?;
    assert_eq!(
        stopped.code,
        ResultCode::RecoveryRequired,
        "{:?}",
        stopped.data
    );
    assert_ne!(stopped.outcome, Outcome::Partial);
    assert_eq!(
        actions(&stopped),
        [
            RecoveryActionKind::RequestRetry,
            RecoveryActionKind::RepoInspect
        ]
    );
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    Ok(())
}

// Conformance.

fn conforming(verb: Verb, rule: &mut dyn FnMut(&conformance::Subject<'_>)) -> Result<(), String> {
    use conformance::{Ask, NO_SUCH_CONFIRMATION, Recorded as Held, Subject};
    let w = remote(verb).map_err(|_| "a world holding the verb's item".to_owned())?;
    let confirmation = OnceCell::new();
    let preview = || -> String {
        confirmation
            .get_or_init(|| confirmation_of(&prepared(&w.service, verb, &w.root, verb.id())))
            .clone()
    };
    rule(&Subject {
        outdate: Some(&|| {
            preview();
            dirty_primary(&w.root).expect("a dirty primary");
        }),
        call: &|id, ask| {
            let presented = match ask {
                Ask::Same | Ask::Changed => Some(preview()),
                Ask::Refused => Some(NO_SUCH_CONFIRMATION.to_owned()),
                Ask::Unconsented => None,
            };
            let mutation = match ask {
                // Another item: a changed input under a finished request's ID.
                Ask::Changed => verb.mutation(&w.root, UNKNOWN),
                Ask::Same | Ask::Refused | Ask::Unconsented => verb.mutation(&w.root, verb.id()),
            };
            let envelope = presenting(&w, id, presented.as_deref(), mutation);
            serde_json::to_vec(&envelope).expect("an envelope serializes")
        },
        record: &|id| {
            record(&w, id).map(|record| Held {
                finished: record.state == RequestState::Finished,
                image: format!("{record:?}"),
            })
        },
        request_rows: &|| {
            w.db()
                .expect("the database")
                .query_row("SELECT COUNT(*) FROM request_records", [], |row| row.get(0))
                .expect("the request records")
        },
    });
    Ok(())
}

pub(super) fn conforming_promote(
    rule: &mut dyn FnMut(&conformance::Subject<'_>),
) -> Result<(), String> {
    conforming(Verb::Promote, rule)
}

pub(super) fn conforming_close(
    rule: &mut dyn FnMut(&conformance::Subject<'_>),
) -> Result<(), String> {
    conforming(Verb::Close, rule)
}

fn conformance_of(verb: Verb) -> Result<(), FixtureError> {
    conformance_row(verb.command())
}

// A parent no request record holds, begun through the domain's own entry point.

/// The domain's own call, with what its preview consented to, stopped by
/// whatever `service` is set to stop at. Returns the parent's operation, whose
/// record each world's helper counts.
pub(super) fn begun_outside(
    service: &RepositoryService,
    verb: Verb,
    root: &Path,
) -> Result<String, FixtureError> {
    begun_outside_after(service, verb, root, || Ok(()))
}

/// `begun_outside`, with `between` run after its preview and before its call.
pub(super) fn begun_outside_after(
    service: &RepositoryService,
    verb: Verb,
    root: &Path,
    between: impl FnOnce() -> Result<(), FixtureError>,
) -> Result<String, FixtureError> {
    let operation_id = OperationId::new();
    let item_id: canonical::ItemId = verb.id().parse().map_err(|_| FixtureError)?;
    let mut session = SessionCredentials::new(Provider);
    match verb {
        Verb::Promote => {
            let DocumentPromotionPreflight::Ready(preview) = fixed(
                service.preview_document_promotion(PreviewDocumentPromotionRequest {
                    root: root.to_owned(),
                    item_id: item_id.clone(),
                }),
            )?
            else {
                return Err(FixtureError);
            };
            between()?;
            // A stop past integration is an outcome with its cleanup pending,
            // and one before it is an error: the parent stands either way.
            let _stopped = service.promote_document(
                PromoteDocumentRequest {
                    root: root.to_owned(),
                    operation_id,
                    item_id,
                    expected: preview.expectation(),
                    approval: None,
                    confirmed_identity: None,
                },
                &mut session,
            );
        }
        Verb::Close => {
            let TicketClosurePreflight::Ready(preview) =
                fixed(service.preview_ticket_closure(PreviewTicketClosureRequest {
                    root: root.to_owned(),
                    item_id: item_id.clone(),
                    confirmed_identity: None,
                }))?
            else {
                return Err(FixtureError);
            };
            between()?;
            let _stopped = service.close_ticket(
                CloseTicketRequest {
                    root: root.to_owned(),
                    operation_id,
                    item_id,
                    expected: preview.expectation(),
                    approval: None,
                    confirmed_identity: None,
                },
                &mut session,
            );
        }
    }
    Ok(operation_id.to_string())
}

// The design's Identity table, with `01M5MK57`'s unusable identities beside a
// missing one. Each counts as none.

const BRACKETED_NAME: &str = "Example <fixture@example.invalid>";
/// Git drops a trailing comma: the commit would carry another name.
const TRIMMED_NAME: &str = "Example Person,";

fn configure_identity(repo: &git2::Repository, name: &str) -> Result<(), FixtureError> {
    let mut config = fixed(repo.config())?;
    fixed(config.set_str("user.name", name))?;
    fixed(config.set_str("user.email", "fixture@example.invalid"))
}

fn assert_identity_required(envelope: &Envelope<PrepareDataDto>) {
    assert_eq!(envelope.code, ResultCode::IdentityRequired);
    assert_eq!(blockers_of(envelope), [LifecycleBlocker::IdentityRequired]);
    assert_eq!(
        prepare_actions(envelope),
        [RecoveryActionKind::RepoIdentitySet]
    );
}

/// A merge commit is planned and nothing else blocks.
fn identity_prepare_promote(name: Option<&str>) -> Result<(), FixtureError> {
    let verb = Verb::Promote;
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    match name {
        Some(name) => configure_identity(&repo, name)?,
        None => forget_identity(&repo)?,
    }
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_identity_required(&envelope);
    if name.is_none() {
        golden_at(
            &local.root,
            "document_promote_identity_required",
            Some(BLOCKED),
            &envelope,
        );
    }
    assert_eq!(parents(&local.db()?, verb)?, 0);
    configure_identity(&repo, "Fixture")?;
    confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    Ok(())
}

fn identity_prepare_close(name: &str) -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let local = Local::holding(verb)?;
    configure_identity(&local.repo()?, name)?;
    assert_identity_required(&prepared(&local.service, verb, &local.root, verb.id()));
    assert_eq!(parents(&local.db()?, verb)?, 0);
    Ok(())
}

/// R-3: what else stands in the way is what a prepare names.
fn identity_prepare_check_is_last() -> Result<(), FixtureError> {
    let verb = Verb::Promote;
    let local = Local::holding(verb)?;
    forget_identity(&local.repo()?)?;
    dirty_primary(&local.root)?;
    let envelope = prepared(&local.service, verb, &local.root, verb.id());
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::PrimaryDirty]);
    Ok(())
}

/// An identity lost since the preview: the answer says so, with no record,
/// nothing changed, and a new prepare says the same.
fn identity_unusable_after_prepare(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    let main = fixed(repo.refname_to_id(MAIN))?;
    let tip = fixed(repo.refname_to_id(verb.branch()))?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    configure_identity(&repo, BRACKETED_NAME)?;
    let configuration = fixed(std::fs::read(repo.path().join("config")))?;
    let envelope = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(
        envelope.code,
        ResultCode::IdentityRequired,
        "{:?}",
        envelope.data
    );
    assert_eq!(actions(&envelope), [RecoveryActionKind::RepoIdentitySet]);
    assert_eq!(local_state(&local, FIRST), None);
    assert_eq!(parents(&local.db()?, verb)?, 0);
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, main);
    assert_eq!(fixed(repo.refname_to_id(verb.branch()))?, tip);
    assert_eq!(
        fixed(std::fs::read(repo.path().join("config")))?,
        configuration
    );
    assert_identity_required(&prepared(&local.service, verb, &local.root, verb.id()));
    Ok(())
}

/// A finished request's resend keeps its stored outcome, whatever the
/// identity has become.
fn identity_finished_resend(verb: Verb) -> Result<(), FixtureError> {
    let local = Local::holding(verb)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let done = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    let repo = local.repo()?;
    let main = fixed(repo.refname_to_id(MAIN))?;
    forget_identity(&repo)?;
    let again = resent(&local.service, FIRST, verb, &local.root);
    assert_eq!(again.code, ResultCode::Ok, "{:?}", again.data);
    assert_eq!(again.data, done.data);
    assert_eq!(again.effects, done.effects);
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, main);
    Ok(())
}

/// A context child that must merge a peer's commit with the identity gone:
/// `identity_required`, kept, and the same request continues.
fn identity_child_stop_continues(verb: Verb) -> Result<(), FixtureError> {
    let mut w = remote(verb)?;
    fixed(w.sync(w.request(context_target(verb)?)))?;
    let peer = fixed(w.peer.workdir().ok_or(FixtureError).map(Path::to_owned))?;
    {
        let mut fetch = git2::FetchOptions::new();
        fetch.remote_callbacks(callbacks(&w.server));
        fixed(fixed(w.peer.find_remote("origin"))?.fetch(
            &[format!("+{0}:{0}", verb.branch())],
            Some(&mut fetch),
            None,
        ))?;
    }
    commit_in(&peer, verb.branch(), "peer.txt", b"the peer's\n")?;
    push_peer(&w.peer, &w.server, verb.branch())?;
    commit_in(
        &verb.worktree(&w.root),
        verb.branch(),
        "own.txt",
        b"the owner's\n",
    )?;
    stopped_at(&mut w, verb, FailurePoint::AfterConfirmed)?;
    let repo = w.repo()?;
    forget_identity(&repo)?;
    let stopped = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(
        stopped.code,
        ResultCode::IdentityRequired,
        "{:?}",
        stopped.data
    );
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    assert_eq!(merges_on_primary(&repo)?, 0);
    configure_identity(&repo, "Fixture")?;
    // It goes on from the stop: the child finishes its merge. What it merged
    // is a peer's commit the preview never showed, so the request ends as one
    // that never stopped does in this world, which checked: `external_change`.
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.operation_id, stopped.operation_id);
    assert_eq!(done.code, ResultCode::ExternalChange, "{:?}", done.data);
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Finished));
    let unfinished: i64 = fixed(w.db()?.query_row(
        "SELECT count(*) FROM remote_operation_records WHERE phase != 'completed'",
        [],
        |row| row.get(0),
    ))?;
    assert_eq!(
        unfinished, 0,
        "the child's stopped row went on and finished"
    );
    assert_eq!(merges_on_primary(&repo)?, 0);
    Ok(())
}

/// Already contained: no merge commit, so no identity is needed.
fn identity_contained_needs_none() -> Result<(), FixtureError> {
    let verb = Verb::Promote;
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    let tip = fast_forward_primary(&repo, verb)?;
    forget_identity(&repo)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let done = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, tip);
    Ok(())
}

/// A closure already recorded, already contained: nothing to sign.
fn identity_existing_closure_needs_none() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let local = Local::holding(verb)?;
    let worktree = verb.worktree(&local.root);
    let path = format!(".manyhands/tickets/{}/ticket.md", verb.id());
    let source = fixed(std::fs::read_to_string(worktree.join(&path)))?;
    let closed = source.replacen(
        "---\n",
        "---\nclosed_at: 2027-01-15T08:00:00Z\nclosed_by: Fixture <fixture@example.invalid>\n",
        1,
    );
    commit_in(&worktree, verb.branch(), &path, closed.as_bytes())?;
    let repo = local.repo()?;
    let tip = fast_forward_primary(&repo, verb)?;
    forget_identity(&repo)?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    let done = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, tip);
    Ok(())
}

/// The digest binds `closed_by`: another usable identity is an external
/// change, and a new prepare shows it.
fn identity_changed_since_prepare() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    let confirmation = confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    configure_identity(&repo, "Someone Else")?;
    let envelope = called(
        &local.service,
        FIRST,
        Some(&confirmation),
        verb.mutation(&local.root, verb.id()),
    );
    assert_eq!(
        envelope.code,
        ResultCode::ExternalChange,
        "{:?}",
        envelope.data
    );
    assert_eq!(actions(&envelope), [RecoveryActionKind::RequestPrepare]);
    assert_ne!(local_state(&local, FIRST), Some(RequestState::Accepted));
    assert_eq!(merges_on_primary(&repo)?, 0);
    confirmation_of(&prepared(&local.service, verb, &local.root, verb.id()));
    Ok(())
}

/// Only a change during the run reaches this: `identity_required`, owed, and
/// the same request continues after an identity is set.
fn identity_lost_past_the_record() -> Result<(), FixtureError> {
    let verb = Verb::Promote;
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterContextSync)?;
    let repo = w.repo()?;
    configure_identity(&repo, BRACKETED_NAME)?;
    let stopped = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(
        stopped.code,
        ResultCode::IdentityRequired,
        "{:?}",
        stopped.data
    );
    assert_eq!(state_of(&w, FIRST), Some(RequestState::Accepted));
    assert_eq!(merges_on_primary(&repo)?, 0);
    configure_identity(&repo, "Fixture")?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.operation_id, stopped.operation_id);
    assert_eq!(merges_on_primary(&repo)?, 1);
    Ok(())
}

/// R-3's second site, past the boundary's own check: no record.
fn identity_domain_refuses_before_its_record() -> Result<(), FixtureError> {
    let verb = Verb::Promote;
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    let main = fixed(repo.refname_to_id(MAIN))?;
    begun_outside_after(&local.service, verb, &local.root, || forget_identity(&repo))?;
    assert_eq!(parents(&local.db()?, verb)?, 0);
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, main);
    Ok(())
}

/// R-21: past the boundary's check, closure's refusal is one terminal row.
fn identity_race_past_the_check() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let local = Local::holding(verb)?;
    let repo = local.repo()?;
    let main = fixed(repo.refname_to_id(MAIN))?;
    begun_outside_after(&local.service, verb, &local.root, || {
        configure_identity(&repo, BRACKETED_NAME)
    })?;
    let steps: String = fixed(local.db()?.query_row(
        "SELECT group_concat(step) FROM ticket_closures",
        [],
        |row| row.get(0),
    ))?;
    assert_eq!(steps, "abandoned");
    assert_eq!(fixed(repo.refname_to_id(MAIN))?, main);
    Ok(())
}

/// `closed_by` comes from the checkpoint's commit.
fn identity_none_needed_after_a_checkpoint() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let mut w = remote(verb)?;
    stopped_at(&mut w, verb, FailurePoint::AfterClosureCheckpoint)?;
    let repo = w.repo()?;
    configure_identity(&repo, BRACKETED_NAME)?;
    let done = resent(&w.service, FIRST, verb, &w.root);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(merges_on_primary(&repo)?, 1);
    Ok(())
}

/// `01M669FJR2`'s journey where the transport's runtime is initialized, as in
/// the binary: past the clean check to what is really missing, a key.
fn remote_select_then_sync_finds_no_key() -> Result<(), FixtureError> {
    let local = Local::empty()?;
    fixed(local.service.add_remote(AddRemoteRequest {
        root: local.root.clone(),
        name: "origin".into(),
        url: "git@example.invalid:project.git".into(),
        operation_id: OperationId::new(),
    }))?;
    fixed(
        local
            .service
            .set_publication_remote(SetPublicationRemoteRequest {
                root: local.root.clone(),
                name: Some("origin".into()),
                operation_id: OperationId::new(),
            }),
    )?;
    let synchronized = local.service.execute(
        MutationCall {
            request_id: request(FIRST),
            confirmation: None,
            mutation: Mutation::RepoSync(RepoSyncInput {
                root: local.root.clone(),
            }),
        },
        &mut SessionCredentials::new(Provider),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    assert_eq!(synchronized.code, ResultCode::NoSelectedKey);
    Ok(())
}

// Decision 29: once the library has confirmed the remote took a push, the
// tracking ref of what it pushed is moved to it, as plain Git moves it.

const TRACKING_MAIN: &str = "refs/remotes/origin/main";

fn tracking_of(w: &World, reference: &str) -> Result<Option<git2::Oid>, FixtureError> {
    Ok(w.repo()?.refname_to_id(reference).ok())
}

fn context_tracking(verb: Verb) -> String {
    verb.branch()
        .replacen("refs/heads/", "refs/remotes/origin/", 1)
}

fn confirmed_call(w: &World, verb: Verb, id: &str) -> Envelope<MutationDataDto> {
    let confirmation = confirmation_of(&prepared(&w.service, verb, &w.root, verb.id()));
    called(
        &w.service,
        id,
        Some(&confirmation),
        verb.mutation(&w.root, verb.id()),
    )
}

/// Task 11's sequence: a published promotion, then a close prepares with no
/// poll between them.
fn tracking_promotion_then_close() -> Result<(), FixtureError> {
    let w = remote(Verb::Promote)?;
    Verb::Close.save(&w.service, &w.root)?;
    let done = confirmed_call(&w, Verb::Promote, FIRST);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    assert_eq!(done.effects.publication, PublicationEffect::Published);
    let main = fixed(w.repo()?.refname_to_id(MAIN))?;
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, Some(main));
    let envelope = prepared(&w.service, Verb::Close, &w.root, Verb::Close.id());
    assert_eq!(envelope.code, ResultCode::Ok, "{:?}", envelope.data);
    Ok(())
}

/// A ticket just closed and published reads as closed, from current tracking.
fn tracking_just_closed() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    let done = confirmed_call(&w, verb, FIRST);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    let envelope = prepared(&w.service, verb, &w.root, verb.id());
    assert_eq!(
        envelope.code,
        ResultCode::TicketClosed,
        "{:?}",
        envelope.data
    );
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::AlreadyClosed]);
    Ok(())
}

/// A context never fetched gets its tracking ref from the push: a fetch of
/// the pushed ref from the Fetch endpoint makes it, as a poll would.
fn tracking_item_sync() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    let pushes = accepted(&w.server);
    let synced = execute(&w, FIRST, item_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    assert_eq!(accepted(&w.server), pushes + 1);
    let published = fixed(w.repo()?.refname_to_id(verb.branch()))?;
    assert_eq!(tracking_of(&w, &context_tracking(verb))?, Some(published));
    Ok(())
}

const POLL_REQUEST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FJ5";

fn polled(w: &World, id: &str) -> Envelope<MutationDataDto> {
    execute(
        w,
        id,
        Mutation::PollOnce(PollOnceInput {
            root: w.root.clone(),
        }),
    )
}

/// Decision 35 (Task 15's F6): a context published whose tracking ref is
/// gone (a cache loss: the push itself makes one, since vh-ymjt9). Once
/// another item's promotion has run, the close prepare reads the remote state as unknown, not
/// deleted: `history_unknown`, `repo.inspect`. After a poll it is ready.
fn tracking_published_untracked_context_is_unknown() -> Result<(), FixtureError> {
    let w = remote(Verb::Promote)?;
    Verb::Close.save(&w.service, &w.root)?;
    let synced = execute(&w, SECOND, item_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    let tracking = context_tracking(Verb::Close);
    assert!(tracking_of(&w, &tracking)?.is_some());
    fixed(fixed(w.repo()?.find_reference(&tracking))?.delete())?;
    let done = confirmed_call(&w, Verb::Promote, FIRST);
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    let envelope = prepared(&w.service, Verb::Close, &w.root, Verb::Close.id());
    assert_eq!(
        envelope.code,
        ResultCode::RecoveryRequired,
        "{:?}",
        envelope.data
    );
    assert_eq!(blockers_of(&envelope), [LifecycleBlocker::HistoryUnknown]);
    assert_eq!(
        prepare_actions(&envelope),
        [RecoveryActionKind::RepoInspect]
    );
    let poll = polled(&w, POLL_REQUEST);
    assert_eq!(poll.code, ResultCode::Ok, "{:?}", poll.data);
    let envelope = prepared(&w.service, Verb::Close, &w.root, Verb::Close.id());
    assert_eq!(envelope.code, ResultCode::Ok, "{:?}", envelope.data);
    Ok(())
}

/// Decision 35: a deletion a fetch has observed still answers
/// `remote_context_deleted`, once the tracking ref is gone (a user's prune).
/// A poll first sees the branch advertised, then a second sees it gone, as
/// `tests/document_promotion/journeys.rs`'s D5 row stages it.
fn tracking_a_fetched_deletion_is_deleted() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    fixed(w.sync(w.request(context_target(verb)?)))?;
    let poll = polled(&w, SECOND);
    assert_eq!(poll.code, ResultCode::Ok, "{:?}", poll.data);
    fixed(fixed(w.bare()?.find_reference(verb.branch()))?.delete())?;
    let poll = polled(&w, POLL_REQUEST);
    assert_eq!(poll.code, ResultCode::Ok, "{:?}", poll.data);
    if let Ok(mut tracking) = w.repo()?.find_reference(&context_tracking(verb)) {
        fixed(tracking.delete())?;
    }
    let envelope = prepared(&w.service, verb, &w.root, verb.id());
    assert_eq!(
        envelope.code,
        ResultCode::RecoveryRequired,
        "{:?}",
        envelope.data
    );
    assert_eq!(
        blockers_of(&envelope),
        [LifecycleBlocker::RemoteContextDeleted]
    );
    Ok(())
}

/// One fetched since moves forward to what `item sync` pushed.
fn tracking_item_sync_advances() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    let synced = execute(&w, FIRST, item_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    fixed(w.sync(w.request(context_target(verb)?)))?;
    let published = fixed(w.repo()?.refname_to_id(verb.branch()))?;
    assert_eq!(tracking_of(&w, &context_tracking(verb))?, Some(published));
    commit_in(
        &verb.worktree(&w.root),
        verb.branch(),
        "more.txt",
        b"more\n",
    )?;
    let tip = fixed(w.repo()?.refname_to_id(verb.branch()))?;
    let synced = execute(&w, SECOND, item_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    assert_eq!(tracking_of(&w, &context_tracking(verb))?, Some(tip));
    Ok(())
}

fn tracking_repo_sync() -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let tip = advance(&w.repo()?, MAIN, "published.txt")?;
    let synced = execute(&w, FIRST, repo_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, Some(tip));
    Ok(())
}

/// A push the remote refused moves nothing.
fn tracking_refused_push() -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let before = tracking_of(&w, TRACKING_MAIN)?;
    advance(&w.repo()?, MAIN, "refused.txt")?;
    w.server.reject_primary_updates(true)?;
    let synced = execute(&w, FIRST, repo_sync(&w));
    assert_eq!(synced.code, ResultCode::PushRejected, "{:?}", synced.data);
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, before);
    Ok(())
}

/// Stops the synchronization at `point`.
struct StopAt(RemoteOperationSafePoint);
impl SynchronizationObserver for StopAt {
    fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest {
        if point == self.0 {
            SafePointRequest::Stop
        } else {
            SafePointRequest::Continue
        }
    }
}

fn stopped_sync(
    w: &World,
    point: RemoteOperationSafePoint,
) -> Result<(SynchronizeRemoteRequest, git2::Oid), FixtureError> {
    let tip = advance(&w.repo()?, MAIN, "stopped.txt")?;
    let request = w.primary();
    let stopped = w.service.synchronize_remote_observed(
        request.clone(),
        &mut SessionCredentials::new(Provider),
        SynchronizationSettings::default(),
        &mut StopAt(point),
    );
    assert!(stopped.is_err(), "the stop holds");
    Ok((request, tip))
}

/// A push that returned and wasn't verified is no confirmed acceptance.
fn tracking_ambiguous_push() -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let before = tracking_of(&w, TRACKING_MAIN)?;
    stopped_sync(&w, RemoteOperationSafePoint::AfterPushReturn)?;
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, before);
    Ok(())
}

/// Verified, and stopped before tracking moved: the same operation's restart
/// reconciles the verified push and moves it.
fn tracking_stop_before_the_update() -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let before = tracking_of(&w, TRACKING_MAIN)?;
    let (request, tip) = stopped_sync(&w, RemoteOperationSafePoint::AfterPushVerification)?;
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, before);
    let mut again = request.clone();
    again.restart = true;
    let done = fixed(w.sync(again))?;
    assert!(
        matches!(
            done,
            SynchronizationResult::Complete(SynchronizationOutcome::Published { oid, .. })
                | SynchronizationResult::IndexPending(IndexPending { authoritative: SynchronizationOutcome::Published { oid, .. }, .. })
                if oid == tip
        ),
        "{done:?}"
    );
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, Some(tip));
    Ok(())
}

/// A push URL apart from the fetch URL: tracking describes Fetch, which the
/// push didn't reach, so it stays where the last fetch left it.
fn tracking_split_endpoints() -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let before = tracking_of(&w, TRACKING_MAIN)?;
    assert!(
        before.is_some(),
        "a fetched tracking ref, which the push could move"
    );
    let push = SshRemoteFixture::start()?;
    push.allow_client_public_key(fixed(russh::keys::PublicKey::from_bytes(
        &w.server.allowed_client_public_key(),
    ))?);
    ssh_privacy::save(&[push.url().into_bytes()])?;
    let repo = w.repo()?;
    let push_repo = fixed(git2::Repository::open_bare(push.repository_path()))?;
    let (source, target) = (fixed(repo.odb())?, fixed(push_repo.odb())?);
    let mut objects = Vec::new();
    fixed(source.foreach(|oid| {
        objects.push(*oid);
        true
    }))?;
    for oid in objects {
        let object = fixed(source.read(oid))?;
        fixed(target.write(object.kind(), object.data()))?;
    }
    let main = fixed(repo.refname_to_id(MAIN))?;
    fixed(push_repo.reference(MAIN, main, true, "owned shared ancestry"))?;
    fixed(repo.remote_set_pushurl("origin", Some(&push.url())))?;
    fixed(w.service.verify_ssh_transport(
        VerifySshTransportRequest {
            root: w.root.clone(),
            direction: SshDirection::Push,
            approval: Some(HostApproval {
                authority: SshAuthority {
                    host: "127.0.0.1".into(),
                    port: push.address().port(),
                },
                expected: None,
                presented: push.host_identity(),
            }),
        },
        &mut SessionCredentials::new(Provider),
    ))?;
    let tip = advance(&repo, MAIN, "split.txt")?;
    let synced = execute(&w, FIRST, repo_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    assert_eq!(fixed(push_repo.refname_to_id(MAIN))?, tip, "pushed to Push");
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, before);
    Ok(())
}

/// At `AfterPushVerification`, moves primary's tracking ref to `to`, as a
/// fetch by another process would, and lets the synchronization go on.
struct MovesTracking {
    root: std::path::PathBuf,
    to: git2::Oid,
}
impl SynchronizationObserver for MovesTracking {
    fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest {
        if point == RemoteOperationSafePoint::AfterPushVerification {
            let repo = git2::Repository::open(&self.root).expect("the clone");
            repo.reference(TRACKING_MAIN, self.to, true, "owned fixture fetch")
                .expect("tracking moved");
        }
        SafePointRequest::Continue
    }
}

/// Tracking moved past the pushed commit (`past`), or beside it, between the
/// push's verification and the update: it is left where it was moved.
fn tracking_moved_before_the_update(past: bool) -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let repo = w.repo()?;
    let base = fixed(repo.refname_to_id(MAIN))?;
    let tip = advance(&repo, MAIN, "pushed.txt")?;
    let moved = commit(
        &repo,
        if past { tip } else { base },
        "moved.txt",
        b"moved\n",
    )?;
    let stopped = w.service.synchronize_remote_observed(
        w.primary(),
        &mut SessionCredentials::new(Provider),
        SynchronizationSettings::default(),
        &mut MovesTracking {
            root: w.root.clone(),
            to: moved,
        },
    );
    // What the synchronization answers isn't the point here, only tracking.
    drop(stopped);
    assert_eq!(
        fixed(w.bare()?.refname_to_id(MAIN))?,
        tip,
        "the push landed"
    );
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, Some(moved));
    Ok(())
}

/// At `AfterPushVerification`, takes the synchronization's reservation from
/// it, as a newer owner does.
struct Fences {
    data: std::path::PathBuf,
}
impl SynchronizationObserver for Fences {
    fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest {
        if point == RemoteOperationSafePoint::AfterPushVerification {
            let db = rusqlite::Connection::open(self.data.join(REGISTRY_FILE)).expect("registry");
            db.execute(
                "UPDATE remote_operation_records SET owner_epoch = owner_epoch + 1
                  WHERE outcome IS NULL",
                [],
            )
            .expect("fenced");
        }
        SafePointRequest::Continue
    }
}

/// A synchronization fenced at its verification safe point stops there, so
/// tracking stays where it was, though the push landed.
fn tracking_fenced_at_verification() -> Result<(), FixtureError> {
    let w = remote(Verb::Close)?;
    let before = tracking_of(&w, TRACKING_MAIN)?;
    let tip = advance(&w.repo()?, MAIN, "fenced.txt")?;
    let stopped = w.service.synchronize_remote_observed(
        w.primary(),
        &mut SessionCredentials::new(Provider),
        SynchronizationSettings::default(),
        &mut Fences { data: w.data() },
    );
    assert!(stopped.is_err(), "the fence holds");
    assert_eq!(
        fixed(w.bare()?.refname_to_id(MAIN))?,
        tip,
        "the push landed"
    );
    assert_eq!(tracking_of(&w, TRACKING_MAIN)?, before);
    Ok(())
}

/// Decision 32, withdrawn: a context never pushed is published by the run's
/// context child, and cleanup deletes that branch, so the preview's
/// `remote_branch: true` is what happens.
fn never_pushed_context_is_published_then_deleted(verb: Verb) -> Result<(), FixtureError> {
    let w = remote(verb)?;
    assert!(
        fixed(w.bare())?.find_reference(verb.branch()).is_err(),
        "never pushed"
    );
    let preview = prepared(&w.service, verb, &w.root, verb.id());
    assert!(
        preview_details(&preview)?.cleanup.remote_branch,
        "{:?}",
        preview.data
    );
    let before = w.server.receive_updates().len();
    let done = called(
        &w.service,
        FIRST,
        Some(&confirmation_of(&preview)),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    let updates: Vec<_> = w.server.receive_updates()[before..]
        .iter()
        .filter(|update| update.accepted && update.reference == verb.branch())
        .cloned()
        .collect();
    assert_eq!(updates.len(), 2, "published, then deleted");
    assert!(updates[0].old_oid.is_zero() && !updates[0].new_oid.is_zero());
    assert!(updates[1].new_oid.is_zero());
    assert!(
        fixed(w.bare())?.find_reference(verb.branch()).is_err(),
        "deleted"
    );
    Ok(())
}

/// A contained context whose tracking ref is gone (the first push made one;
/// split endpoints or a held lease can still leave a context without): the
/// close deletes its remote branch, guarded by the tip that push put there,
/// and the preview said it would.
fn contained_context_without_tracking_is_deleted_at_its_push() -> Result<(), FixtureError> {
    let verb = Verb::Close;
    let w = remote(verb)?;
    let path = format!(".manyhands/tickets/{ITEM}/ticket.md");
    let worktree = verb.worktree(&w.root);
    let source = fixed(std::fs::read_to_string(worktree.join(&path)))?;
    let closed = source.replacen(
        "---\n",
        "---\nclosed_at: 2027-01-15T08:00:00Z\nclosed_by: Fixture <fixture@example.invalid>\n",
        1,
    );
    commit_in(&worktree, verb.branch(), &path, closed.as_bytes())?;
    let synced = execute(&w, SECOND, item_sync(&w));
    assert_eq!(synced.code, ResultCode::Ok, "{:?}", synced.data);
    let repo = w.repo()?;
    assert!(tracking_of(&w, &context_tracking(verb))?.is_some());
    fixed(fixed(repo.find_reference(&context_tracking(verb)))?.delete())?;
    let tip = fast_forward_primary(&repo, verb)?;
    push_peer(&repo, &w.server, MAIN)?;
    fixed(w.sync(w.primary()))?;
    assert_eq!(tracking_of(&w, &context_tracking(verb))?, None);
    assert_eq!(fixed(w.bare()?.refname_to_id(verb.branch()))?, tip);
    let preview = prepared(&w.service, verb, &w.root, verb.id());
    assert!(
        preview_details(&preview)?.cleanup.remote_branch,
        "{:?}",
        preview.data
    );
    let before = w.server.receive_updates().len();
    let done = called(
        &w.service,
        FIRST,
        Some(&confirmation_of(&preview)),
        verb.mutation(&w.root, verb.id()),
    );
    assert_eq!(done.code, ResultCode::Ok, "{:?}", done.data);
    let updates: Vec<_> = w.server.receive_updates()[before..]
        .iter()
        .filter(|update| update.accepted && update.reference == verb.branch())
        .cloned()
        .collect();
    assert_eq!(updates.len(), 1, "deleted, not published again");
    assert_eq!(updates[0].old_oid, tip);
    assert!(updates[0].new_oid.is_zero());
    assert!(
        fixed(w.bare())?.find_reference(verb.branch()).is_err(),
        "deleted"
    );
    Ok(())
}

// A pull-request repository's close: the ticket's branch, and nothing else.

const PULL_REQUEST_PREVIEW: &str = "pull_request_closure_preview.schema.json";
const PULL_REQUEST_CLOSURE: &str = "pull_request_closure_mutation.schema.json";
const PULL_REQUEST_PROMOTION_PREVIEW: &str = "pull_request_promotion_preview.schema.json";
const PULL_REQUEST_PROMOTION: &str = "pull_request_promotion_mutation.schema.json";
const PULL_REQUEST_LINK: &str = "pull_request_link.schema.json";
/// The configuration's template: the harness's URL is no forge's.
const FORGE_TEMPLATE: &str = "https://forge.example/new?from={source}&to={target}";

/// `prepared`, for a pull-request close or a withdraw: the preview is the
/// pull-request closure's.
fn pull_request_prepared(w: &World, mutation: &Mutation) -> Envelope<PrepareDataDto> {
    pull_request_prepared_as(w, mutation, PULL_REQUEST_PREVIEW, |details| {
        matches!(details, PreviewDetailsDto::PullRequestClosure(_))
    })
}

/// `prepared`, for a pull-request promote: the preview is the promotion's.
fn pull_request_promotion_prepared(w: &World, mutation: &Mutation) -> Envelope<PrepareDataDto> {
    pull_request_prepared_as(w, mutation, PULL_REQUEST_PROMOTION_PREVIEW, |details| {
        matches!(details, PreviewDetailsDto::PullRequestPromotion(_))
    })
}

fn pull_request_prepared_as(
    w: &World,
    mutation: &Mutation,
    preview_schema: &str,
    is_preview: fn(&PreviewDetailsDto) -> bool,
) -> Envelope<PrepareDataDto> {
    let envelope = w.service.prepare(mutation);
    let rendered = serde_json::to_vec(&envelope).expect("an envelope serializes");
    ssh_privacy::clean(
        &rendered,
        &[BODY.as_bytes().to_vec(), TITLE.as_bytes().to_vec()],
    )
    .expect("neither source nor title in a preview");
    let value = serde_json::to_value(&envelope).expect("an envelope serializes");
    schema::check_published("envelope.schema.json", &value).expect("the envelope schema");
    assert!(
        matches!(
            &envelope.data,
            Some(PrepareDataDto::Preview(preview)) if is_preview(&preview.details)
        ),
        "{:?}",
        envelope.data
    );
    schema::check_published(preview_schema, &value["data"]).expect("the preview schema");
    envelope
}

/// `called`, for a pull-request close or a withdraw, then the scan of what the
/// world keeps.
fn pull_request_called(
    w: &World,
    id: &str,
    confirmation: &str,
    mutation: Mutation,
) -> Envelope<MutationDataDto> {
    let envelope = called(&w.service, id, Some(confirmation), mutation);
    w.privacy().expect("redacted durable state");
    envelope
}

fn pull_request_closure_of(
    envelope: &Envelope<MutationDataDto>,
) -> Option<&PullRequestClosureMutationDto> {
    match envelope.data.as_ref() {
        Some(MutationDataDto::PullRequestClosure(data)) => Some(data),
        _ => None,
    }
}

fn pull_request_promotion_of(
    envelope: &Envelope<MutationDataDto>,
) -> Option<&PullRequestPromotionMutationDto> {
    match envelope.data.as_ref() {
        Some(MutationDataDto::PullRequestPromotion(data)) => Some(data),
        _ => None,
    }
}

/// A pull-request repository's close, the same close again, `item sync`, a
/// withdraw and a close again publish the ticket's branch and nothing else;
/// a document's promote and the same promote again then publish the
/// document's branch and nothing else.
///
/// Why SSH: no non-SSH publication remote can be selected, and the property
/// is that only the item's own branch reaches the server (decision 11): the
/// server's primary is never pushed, and no other ref is. The decisions
/// behind each answer are pinned by library tests; this case checks that the
/// pieces connect, and writes the goldens that only a server can make.
fn a_pull_request_close_publishes_only_the_ticket_branch() -> Result<(), FixtureError> {
    const SYNC: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV1";
    const CLOSE: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV2";
    const CLOSE_AGAIN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV3";
    const ITEM_SYNC: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV4";
    const WITHDRAW: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV5";
    const CLOSE_LAST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV6";
    const PROMOTE: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV7";
    const PROMOTE_AGAIN: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV8";
    const POLL_MERGED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FV9";
    const CLEANUP: &str = "01ARZ3NDEKTSV4RRFFQ69G5FVA";
    const POLL_LAST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FVB";
    let verb = Verb::Close;
    let w = World::plain_key()?;
    trust(&w)?;
    let bare = w.bare()?;
    let served = |reference: &str| bare.refname_to_id(reference).ok();
    let ticket = || served(verb.branch()).ok_or(FixtureError);
    // Whether the ticket's file at `commit`, on the server, holds a closure.
    let closure_on_server = |commit: git2::Oid| -> Result<bool, FixtureError> {
        let entry = fixed(fixed(bare.find_commit(commit))?.tree().and_then(|tree| {
            tree.get_path(Path::new(&format!(".manyhands/tickets/{ITEM}/ticket.md")))
        }))?;
        let blob = fixed(bare.find_blob(entry.id()))?;
        Ok(String::from_utf8_lossy(blob.content()).contains("closed_at:"))
    };
    let source = verb.branch().strip_prefix("refs/heads/").unwrap();
    let url = format!("https://forge.example/new?from={source}&to=main");
    let link = PullRequestDto {
        source: source.to_owned(),
        target: "main".to_owned(),
        forge: None,
        url: Some(url.clone()),
    };

    // 1. The peer commits a pull-request configuration and pushes it, and a
    // sync of the clone brings its primary up to it (Cycle 01 K-2). A
    // configuration the peer committed records no setup.
    let workdir = w.peer.workdir().ok_or(FixtureError)?;
    let mut config = fixed(canonical::parse_repository_config(&fixed(
        std::fs::read_to_string(workdir.join(".manyhands/config.toml")),
    )?))?;
    config.unknown.insert(
        "integration".into(),
        toml::Value::String("pull_request".into()),
    );
    let mut forge = toml::Table::new();
    forge.insert(
        "pull_request_url".into(),
        toml::Value::String(FORGE_TEMPLATE.into()),
    );
    config
        .unknown
        .insert("forge".into(), toml::Value::Table(forge));
    let source_text = fixed(canonical::serialize_repository_config(&config))?;
    let base = fixed(w.peer.refname_to_id(MAIN))?;
    let configured = commit_path(
        &w.peer,
        base,
        ".manyhands/config.toml",
        source_text.as_bytes(),
    )?;
    fixed(w.peer.reference(MAIN, configured, true, "fixture"))?;
    push_peer(&w.peer, &w.server, MAIN)?;
    let synced = execute(&w, SYNC, repo_sync(&w));
    assert_current(&synced);
    let inspected = fixed(w.service.inspect_repository(&w.root))?;
    assert_eq!(
        inspected.configuration.integration.as_deref(),
        Some("pull_request")
    );
    assert_eq!(inspected.setup, None);
    let primary = served(MAIN).ok_or(FixtureError)?;
    assert_eq!(primary, configured);
    verb.save(&w.service, &w.root)?;
    let local_primary = fixed(w.repo()?.refname_to_id(MAIN))?;
    assert_eq!(local_primary, primary);
    let before = w.server.receive_updates().len();
    // Since `since`, only `branch` has reached the server, and every push of
    // it is taken: a push of any other ref, or one refused, fails here. Each
    // group of steps names its own branch and its own start (E-13).
    let only_pushed = |branch: &str, since: usize| {
        let updates = w.server.receive_updates();
        assert!(updates.len() >= since);
        for update in &updates[since..] {
            assert_eq!(update.reference, branch, "{update:?}");
            assert!(update.accepted, "{update:?}");
        }
        updates.len()
    };

    // 2. The close: its preview is the pull-request closure's, and the
    // answer is `ok`, with the link and the branch at the closure's commit.
    let mutation = || verb.mutation(&w.root, verb.id());
    let preview = pull_request_prepared(&w, &mutation());
    let confirmation = confirmation_of(&preview);
    let Some(PrepareDataDto::Preview(details)) = &preview.data else {
        return Err(FixtureError);
    };
    let PreviewDetailsDto::PullRequestClosure(details) = &details.details else {
        return Err(FixtureError);
    };
    assert_eq!(details.action, PullRequestClosureAction::Close);
    assert_eq!(details.closure.recording, LifecycleRecording::Record);
    assert_eq!(details.pull_request.as_ref(), Some(&link));
    let closed = pull_request_called(&w, CLOSE, &confirmation, mutation());
    assert_eq!(closed.code, ResultCode::Ok, "{:?}", closed.data);
    assert_eq!(closed.outcome, Outcome::Success);
    assert_eq!(closed.recovery, []);
    let data = pull_request_closure_of(&closed).ok_or(FixtureError)?;
    // The server holds the closure's commit on the ticket's branch, and has
    // had nothing but that branch pushed.
    let checkpoint = ticket()?;
    assert_eq!(data.checkpoint_oid, Some(checkpoint.to_string()));
    assert!(closure_on_server(checkpoint)?);
    assert_eq!(served(MAIN), Some(primary));
    let pushed = only_pushed(verb.branch(), before);
    assert!(pushed > before);
    assert_eq!(data.action, PullRequestClosureAction::Close);
    assert_eq!(
        data.closure.recording,
        PullRequestClosureRecording::Recorded
    );
    assert!(data.closure.closed_at.is_some());
    assert_eq!(
        data.publication,
        Some(PullRequestClosurePublication::Published)
    );
    assert_eq!(data.retired_context, None);
    assert_eq!(data.pull_request.as_ref(), Some(&link));
    assert_eq!(data.blockers, []);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, primary);
    // The branch and its worktree stay: a pull request is what finishes it.
    assert_eq!(fixed(w.repo()?.refname_to_id(verb.branch()))?, checkpoint);
    assert_eq!(state_of(&w, CLOSE), Some(RequestState::Finished));
    golden_at(
        &w.root,
        "ticket_close_pull_request_ok",
        Some(PULL_REQUEST_CLOSURE),
        &closed,
    );

    // 3. The close again finds the closure and says so: `already_closing`,
    // with nothing new on the server.
    let preview = pull_request_prepared(&w, &mutation());
    let confirmation = confirmation_of(&preview);
    let again = pull_request_called(&w, CLOSE_AGAIN, &confirmation, mutation());
    assert_eq!(again.code, ResultCode::AlreadyClosing, "{:?}", again.data);
    assert_eq!(again.outcome, Outcome::Success);
    let data = pull_request_closure_of(&again).ok_or(FixtureError)?;
    assert_eq!(
        data.closure.recording,
        PullRequestClosureRecording::Existing
    );
    assert_eq!(data.closure.closed_at, None);
    assert_eq!(data.checkpoint_oid, None);
    assert_eq!(data.pull_request.as_ref(), Some(&link));
    assert_eq!(ticket()?, checkpoint);
    assert_eq!(served(MAIN), Some(primary));
    assert_eq!(only_pushed(verb.branch(), before), pushed);
    golden_at(
        &w.root,
        "ticket_close_already_closing",
        Some(PULL_REQUEST_CLOSURE),
        &again,
    );

    // 4. `item sync` finds the branch current, and gives the link.
    let synchronized = execute(&w, ITEM_SYNC, item_sync(&w));
    assert_eq!(
        synchronized.code,
        ResultCode::AlreadyApplied,
        "{:?}",
        synchronized.data
    );
    assert_eq!(synchronized.effects.publication, PublicationEffect::Current);
    let value = serde_json::to_value(&synchronized.data).expect("data serializes");
    assert_eq!(value["type"], "pull_request_link", "{:?}", synchronized);
    match &synchronized.data {
        Some(MutationDataDto::PullRequestLink(data)) => assert_eq!(data.pull_request, link),
        other => panic!("not a link: {other:?}"),
    }
    assert_eq!(ticket()?, checkpoint);
    assert_eq!(served(MAIN), Some(primary));
    assert_eq!(only_pushed(verb.branch(), before), pushed);
    golden_at(
        &w.root,
        "item_sync_pull_request_link",
        Some(PULL_REQUEST_LINK),
        &synchronized,
    );

    // 5. The withdraw removes the closure from the branch and publishes it:
    // the server's branch moves to the withdraw's commit, and its primary
    // does not.
    let withdrawal = || {
        Mutation::TicketWithdrawClosure(TicketWithdrawClosureInput {
            root: w.root.clone(),
            id: verb.id().parse().unwrap(),
        })
    };
    let preview = pull_request_prepared(&w, &withdrawal());
    let withdraw_confirmation = confirmation_of(&preview);
    let withdrawn = pull_request_called(&w, WITHDRAW, &withdraw_confirmation, withdrawal());
    assert_eq!(withdrawn.code, ResultCode::Ok, "{:?}", withdrawn.data);
    assert_eq!(withdrawn.outcome, Outcome::Success);
    let data = pull_request_closure_of(&withdrawn).ok_or(FixtureError)?;
    let withdraw_commit = ticket()?;
    assert_ne!(withdraw_commit, checkpoint);
    assert!(!closure_on_server(withdraw_commit)?);
    assert_eq!(data.action, PullRequestClosureAction::Withdraw);
    assert_eq!(
        data.closure.recording,
        PullRequestClosureRecording::Withdrawn
    );
    assert_eq!(data.closure.closed_at, None);
    assert_eq!(data.checkpoint_oid, Some(withdraw_commit.to_string()));
    assert_eq!(
        data.publication,
        Some(PullRequestClosurePublication::Published)
    );
    assert_eq!(served(MAIN), Some(primary));
    let pushed_after = only_pushed(verb.branch(), before);
    assert!(pushed_after > pushed);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, primary);
    golden_at(
        &w.root,
        "ticket_withdraw_closure_ok",
        Some(PULL_REQUEST_CLOSURE),
        &withdrawn,
    );

    // 6. The close again records a new closure. Then the same requests sent
    // again answer the identical envelopes, with no connection and no push,
    // and the withdraw's request ID sent with another ticket is a mismatch:
    // rules 1 and 2 of the withdraw's conformance row, which E-12 exempts
    // since a finished withdraw needs a server. The close's replay is of the
    // branch's tip; the withdraw's, sent after it, is of a commit behind it.
    let preview = pull_request_prepared(&w, &mutation());
    let confirmation = confirmation_of(&preview);
    let last = pull_request_called(&w, CLOSE_LAST, &confirmation, mutation());
    assert_eq!(last.code, ResultCode::Ok, "{:?}", last.data);
    let data = pull_request_closure_of(&last).ok_or(FixtureError)?;
    assert_eq!(
        data.closure.recording,
        PullRequestClosureRecording::Recorded
    );
    assert_eq!(data.checkpoint_oid, Some(ticket()?.to_string()));
    assert_ne!(ticket()?, withdraw_commit);
    assert!(closure_on_server(ticket()?)?);
    assert_eq!(served(MAIN), Some(primary));
    let pushed_last = only_pushed(verb.branch(), before);
    assert!(pushed_last > pushed_after);
    let opened = connections(&w);
    let replayed = pull_request_called(&w, CLOSE_LAST, &confirmation, mutation());
    assert_eq!(replayed, last);
    assert_eq!(connections(&w), opened);
    assert_eq!(only_pushed(verb.branch(), before), pushed_last);
    let resent = pull_request_called(&w, WITHDRAW, &withdraw_confirmation, withdrawal());
    assert_eq!(resent, withdrawn);
    assert_eq!(connections(&w), opened);
    assert_eq!(only_pushed(verb.branch(), before), pushed_last);
    let other = Mutation::TicketWithdrawClosure(TicketWithdrawClosureInput {
        root: w.root.clone(),
        id: OTHER_ITEM.parse().unwrap(),
    });
    let mismatched = pull_request_called(&w, WITHDRAW, &withdraw_confirmation, other);
    assert_eq!(mismatched.code, ResultCode::RequestMismatch);
    assert_eq!(connections(&w), opened);
    assert_eq!(only_pushed(verb.branch(), before), pushed_last);

    // 7. A document's promote in the same repository publishes the document's
    // branch and nothing else (Cycle 04, decision 6). The ticket's own steps
    // are over, so these steps count from here, and the ticket's branch is
    // asserted where they left it.
    let ticket_tip = ticket()?;
    let document = Verb::Promote;
    document.save(&w.service, &w.root)?;
    let document_branch = document.branch();
    let document_source = document_branch.strip_prefix("refs/heads/").unwrap();
    let document_link = PullRequestDto {
        source: document_source.to_owned(),
        target: "main".to_owned(),
        forge: None,
        url: Some(format!(
            "https://forge.example/new?from={document_source}&to=main"
        )),
    };
    let promotion = || document.mutation(&w.root, document.id());
    let document_before = w.server.receive_updates().len();
    assert_eq!(served(document_branch), None);

    // The promote: its preview is the promotion's, for a document with no
    // link yet, and the answer is `ok` with the link and the branch
    // published.
    let preview = pull_request_promotion_prepared(&w, &promotion());
    let confirmation = confirmation_of(&preview);
    let Some(PrepareDataDto::Preview(details)) = &preview.data else {
        return Err(FixtureError);
    };
    let PreviewDetailsDto::PullRequestPromotion(details) = &details.details else {
        return Err(FixtureError);
    };
    assert_eq!(details.situation, PullRequestPromotionSituation::First);
    assert_eq!(details.item_id, DOCUMENT);
    assert_eq!(details.pull_request, document_link);
    let promoted = pull_request_called(&w, PROMOTE, &confirmation, promotion());
    assert_eq!(promoted.code, ResultCode::Ok, "{:?}", promoted.data);
    assert_eq!(promoted.outcome, Outcome::Success);
    assert_eq!(promoted.recovery, []);
    // The server holds the document's branch, as this clone does, and has had
    // nothing but that branch pushed; its primary and the ticket's branch are
    // where they were.
    let document_tip = served(document_branch).expect("the server holds the document's branch");
    assert_eq!(
        fixed(w.repo()?.refname_to_id(document_branch))?,
        document_tip
    );
    assert_eq!(served(MAIN), Some(primary));
    assert_eq!(ticket()?, ticket_tip);
    let document_pushed = only_pushed(document_branch, document_before);
    assert!(document_pushed > document_before);
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, primary);
    let data = pull_request_promotion_of(&promoted).ok_or(FixtureError)?;
    assert_eq!(data.item_id, DOCUMENT);
    assert_eq!(
        data.publication,
        Some(PullRequestPromotionPublication::Published)
    );
    assert!(!data.primary_holds);
    assert_eq!(data.pull_request.as_ref(), Some(&document_link));
    assert_eq!(data.blockers, []);
    assert_eq!(state_of(&w, PROMOTE), Some(RequestState::Finished));
    golden_at(
        &w.root,
        "document_promote_pull_request_ok",
        Some(PULL_REQUEST_PROMOTION),
        &promoted,
    );

    // The promote again finds the branch published and says so:
    // `already_applied`, with the same link and nothing new on the server.
    let preview = pull_request_promotion_prepared(&w, &promotion());
    let confirmation = confirmation_of(&preview);
    let Some(PrepareDataDto::Preview(details)) = &preview.data else {
        return Err(FixtureError);
    };
    let PreviewDetailsDto::PullRequestPromotion(details) = &details.details else {
        return Err(FixtureError);
    };
    assert_eq!(details.situation, PullRequestPromotionSituation::Again);
    assert_eq!(details.pull_request, document_link);
    let again = pull_request_called(&w, PROMOTE_AGAIN, &confirmation, promotion());
    assert_eq!(again.code, ResultCode::AlreadyApplied, "{:?}", again.data);
    assert_eq!(again.outcome, Outcome::Noop);
    let data = pull_request_promotion_of(&again).ok_or(FixtureError)?;
    assert_eq!(
        data.publication,
        Some(PullRequestPromotionPublication::Current)
    );
    assert!(!data.primary_holds);
    assert_eq!(data.pull_request.as_ref(), Some(&document_link));
    assert_eq!(data.blockers, []);
    assert_eq!(served(document_branch), Some(document_tip));
    assert_eq!(served(MAIN), Some(primary));
    assert_eq!(ticket()?, ticket_tip);
    assert_eq!(
        only_pushed(document_branch, document_before),
        document_pushed
    );
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, primary);

    // 8. The forge merges the ticket's pull request with a merge commit and
    // keeps the branch (Cycle 05): the server's primary is the forge's
    // commit, and nothing Manyhands did put it there. These steps count from
    // here, with a cursor of their own (E-22), and the steps above stand as
    // they were. The commit's time is fixed, so that its `merged_at` can
    // never equal the poll's own time.
    let after_merge = w.server.receive_updates().len();
    let forge_merge = {
        let signature = fixed(git2::Signature::new(
            "Forge",
            "forge@example.invalid",
            &git2::Time::new(1_790_000_000, 0),
        ))?;
        let parent = fixed(bare.find_commit(primary))?;
        let branch_tip = fixed(bare.find_commit(ticket_tip))?;
        fixed(bare.commit(
            None,
            &signature,
            &signature,
            "Merge pull request",
            &fixed(branch_tip.tree())?,
            &[&parent, &branch_tip],
        ))?
    };
    fixed(bare.reference(MAIN, forge_merge, true, "forge merge"))?;
    assert_eq!(served(MAIN), Some(forge_merge));
    // The branch is kept.
    assert_eq!(ticket()?, ticket_tip);

    // 9. The poll brings the merge, and says the ticket is `merged`, in its
    // target and in its `merged` list; it pushes nothing.
    let polled = execute(
        &w,
        POLL_MERGED,
        Mutation::PollOnce(PollOnceInput {
            root: w.root.clone(),
        }),
    );
    assert_eq!(polled.code, ResultCode::Ok, "{:?}", polled.data);
    assert_eq!(polled.outcome, Outcome::Success);
    let Some(MutationDataDto::Poll(data)) = polled.data.as_ref() else {
        return Err(FixtureError);
    };
    let primary_target = data
        .targets
        .iter()
        .find(|target| target.target.as_deref() == Some(MAIN))
        .ok_or(FixtureError)?;
    assert_eq!(
        primary_target.disposition,
        PollTargetDisposition::FastForwarded
    );
    assert_eq!(
        primary_target.after_oid.as_deref(),
        Some(forge_merge.to_string().as_str())
    );
    let ticket_target = data
        .targets
        .iter()
        .find(|target| target.item_id.as_deref() == Some(ITEM))
        .ok_or(FixtureError)?;
    assert_eq!(ticket_target.kind, Some(ItemDtoKind::Ticket));
    assert_eq!(ticket_target.disposition, PollTargetDisposition::Merged);
    assert_eq!(data.merged.len(), 1, "{:?}", data.merged);
    assert_eq!(data.merged[0].kind, ItemDtoKind::Ticket);
    assert_eq!(data.merged[0].item_id, ITEM);
    assert!(!data.merged[0].merged_at.is_empty());
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, forge_merge);
    assert_eq!(served(MAIN), Some(forge_merge));
    assert_eq!(w.server.receive_updates().len(), after_merge);
    merged_poll_golden(&w, "poll_once_merged", &polled);

    // 10. `context cleanup`: the preview holds nothing the primary lacks, and
    // the remote's copy of the branch is the branch.
    let cleanup = || {
        Mutation::ContextCleanup(ContextCleanupInput {
            root: w.root.clone(),
            id: ITEM.parse().unwrap(),
        })
    };
    let preview = cleanup_prepared(&w, &cleanup());
    let confirmation = confirmation_of(&preview);
    let Some(PrepareDataDto::Preview(details)) = &preview.data else {
        return Err(FixtureError);
    };
    let PreviewDetailsDto::ContextCleanup(details) = &details.details else {
        return Err(FixtureError);
    };
    assert_eq!(details.item_id, ITEM);
    assert_eq!(details.branch, source);
    assert_eq!(
        details.remote_context_oid.as_deref(),
        Some(ticket_tip.to_string().as_str())
    );
    assert_eq!(details.primary_oid, forge_merge.to_string());
    assert!(details.unheld.is_empty(), "{:?}", details.unheld);
    assert_eq!(w.server.receive_updates().len(), after_merge);

    // 11. The confirm deletes the ticket's branch from the server: the only
    // ref update since the merge, accepted, to the zero OID.
    let cleaned = cleanup_called(&w, CLEANUP, &confirmation, cleanup());
    assert_eq!(cleaned.code, ResultCode::Ok, "{:?}", cleaned.data);
    assert_eq!(cleaned.outcome, Outcome::Success);
    assert_eq!(cleaned.recovery, []);
    let Some(MutationDataDto::ContextCleanup(data)) = cleaned.data.as_ref() else {
        return Err(FixtureError);
    };
    assert_eq!(data.item_id, ITEM);
    assert_eq!(
        data.remote_branch,
        Some(ContextCleanupRemoteBranch::Deleted)
    );
    assert_eq!(data.pending, None);
    let updates = w.server.receive_updates();
    assert_eq!(
        updates[after_merge..].len(),
        1,
        "one deletion and nothing else: {:?}",
        &updates[after_merge..]
    );
    let deletion = &updates[after_merge];
    assert_eq!(deletion.reference, verb.branch(), "{deletion:?}");
    assert_eq!(deletion.old_oid, ticket_tip, "{deletion:?}");
    assert!(deletion.new_oid.is_zero(), "{deletion:?}");
    assert!(deletion.accepted, "{deletion:?}");
    assert_eq!(served(verb.branch()), None);
    // The forge's merge is still the primary, and the document's branch is
    // where it was; here, the branch is gone.
    assert_eq!(served(MAIN), Some(forge_merge));
    assert_eq!(served(document_branch), Some(document_tip));
    assert!(w.repo()?.refname_to_id(verb.branch()).is_err());
    assert_eq!(fixed(w.repo()?.refname_to_id(MAIN))?, forge_merge);
    assert_eq!(state_of(&w, CLEANUP), Some(RequestState::Finished));
    golden_at(
        &w.root,
        "context_cleanup_ok",
        Some(CLEANUP_MUTATION),
        &cleaned,
    );

    // 12. A last poll finds nothing to do: no ticket merged, nothing listed,
    // nothing pushed.
    let last_poll = execute(
        &w,
        POLL_LAST,
        Mutation::PollOnce(PollOnceInput {
            root: w.root.clone(),
        }),
    );
    assert_eq!(last_poll.code, ResultCode::Ok, "{:?}", last_poll.data);
    let Some(MutationDataDto::Poll(data)) = last_poll.data.as_ref() else {
        return Err(FixtureError);
    };
    assert_eq!(data.merged, []);
    assert!(
        data.targets
            .iter()
            .all(|target| target.disposition != PollTargetDisposition::Merged),
        "{:?}",
        data.targets
    );
    let primary_target = data
        .targets
        .iter()
        .find(|target| target.target.as_deref() == Some(MAIN))
        .ok_or(FixtureError)?;
    assert_eq!(primary_target.disposition, PollTargetDisposition::Current);
    assert_eq!(served(MAIN), Some(forge_merge));
    assert_eq!(w.server.receive_updates().len(), after_merge + 1);
    Ok(())
}

const CLEANUP_PREVIEW: &str = "context_cleanup_preview.schema.json";
const CLEANUP_MUTATION: &str = "context_cleanup_mutation.schema.json";
const POLL_REPORT: &str = "poll_mutation.schema.json";

/// `prepared`, for `context cleanup`: the preview is the cleanup's, and holds
/// no title or body.
fn cleanup_prepared(w: &World, mutation: &Mutation) -> Envelope<PrepareDataDto> {
    pull_request_prepared_as(w, mutation, CLEANUP_PREVIEW, |details| {
        matches!(details, PreviewDetailsDto::ContextCleanup(_))
    })
}

/// `called`, for `context cleanup`, then the scan of what the world keeps.
fn cleanup_called(
    w: &World,
    id: &str,
    confirmation: &str,
    mutation: Mutation,
) -> Envelope<MutationDataDto> {
    let envelope = w.service.execute(
        MutationCall {
            request_id: request(id),
            confirmation: Some(ConfirmationId::parse(confirmation).unwrap()),
            mutation,
        },
        &mut SessionCredentials::new(Provider),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    let rendered = serde_json::to_vec(&envelope).expect("an envelope serializes");
    ssh_privacy::clean(
        &rendered,
        &[
            BODY.as_bytes().to_vec(),
            TITLE.as_bytes().to_vec(),
            b"fixture@example.invalid".to_vec(),
        ],
    )
    .expect("neither source nor closed_by in a result");
    let value = serde_json::to_value(&envelope).expect("an envelope serializes");
    schema::check_published("envelope.schema.json", &value).expect("the envelope schema");
    schema::check_published(CLEANUP_MUTATION, &value["data"]).expect("the cleanup data schema");
    w.privacy().expect("redacted durable state");
    envelope
}

/// A golden of the poll's answer with the merge in it, with what differs from
/// run to run replaced, as `c5_poll`'s `golden_once` replaces it, and the
/// merge's time.
fn merged_poll_golden(w: &World, name: &str, envelope: &Envelope<MutationDataDto>) {
    let Some(MutationDataDto::Poll(data)) = envelope.data.as_ref() else {
        panic!("{name}: a poll's data");
    };
    let mut replaced: Vec<(String, &str)> = Vec::new();
    for target in &data.targets {
        for oid in [&target.before_oid, &target.after_oid]
            .into_iter()
            .flatten()
        {
            replaced.push((oid.clone(), "<oid>"));
        }
    }
    replaced.push((data.completed_at.clone(), "<completed_at>"));
    if let Some(next) = &data.next_eligible_at {
        replaced.push((next.clone(), "<next_eligible_at>"));
    }
    for entry in &data.merged {
        replaced.push((entry.merged_at.clone(), "<merged_at>"));
    }
    let replaced: Vec<(&str, &str)> = replaced
        .iter()
        .map(|(found, placeholder)| (found.as_str(), *placeholder))
        .collect();
    let root = w.root.canonicalize().expect("the root");
    mutation_golden::assert_contract_at(
        name,
        root.to_str().expect("a UTF-8 root"),
        Some(POLL_REPORT),
        &replaced,
        envelope,
    );
}
