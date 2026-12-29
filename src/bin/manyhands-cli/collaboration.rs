//! The collaboration verbs that take no input: `item sync`, `item
//! republish`, `repo sync`, `operation resume` and `operation abandon`.
//! Each is C2's driver around one library mutation. The stoppable ones run
//! inside the Ctrl-C window (`mutate.rs`), and their results are rendered
//! by `human_collaboration`.

use std::path::{Path, PathBuf};

use clap::ArgMatches;
use manyhands::{
    canonical::ItemId,
    repository::{
        AuthoringKind, ConflictResolutionMutationDto, ItemDtoKind, ItemRepublishInput,
        ItemSyncInput, Mutation, MutationDataDto, OperationAbandonInput, OperationId,
        OperationResumeInput, RepoSyncInput, RepositoryService, RequestId,
    },
    results::{Envelope, ResultCode},
};

use crate::{
    admin, authoring,
    catalog::CommandSpec,
    fill,
    human_collaboration::{self, Seen},
    human_lifecycle,
    mutate::{self, Extras, MutationFlags, Session},
    render::{self, Output},
};

pub fn item_sync(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    item(service, session, spec, args, |root, kind, id| {
        Mutation::ItemSync(ItemSyncInput { root, kind, id })
    })
}

/// C2's confirmed flow: `--prepare`, `--confirm`, or consent at a terminal.
pub fn item_republish(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    item(service, session, spec, args, |root, kind, id| {
        Mutation::ItemRepublish(ItemRepublishInput { root, kind, id })
    })
}

/// A verb on one item, whose kind R-2 reads before the request is built.
fn item(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
    build: fn(PathBuf, AuthoringKind, ItemId) -> Mutation,
) -> Output {
    let (flags, root, id) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        let id = authoring::item_id(session, spec, args, flags.request_id)?;
        Ok((flags, root, id))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    // R-2: C3's fill read gives the item's kind before the request is
    // built, and its refusal is the verb's.
    let kind = match fill::read_any_item(service, session, spec, &root, &id, flags.request_id) {
        Ok((_, item)) => authoring_kind(item.kind),
        Err(out) => return out,
    };
    run(service, session, spec, flags, None, &mut |_| {
        build(root.clone(), kind, id.clone())
    })
}

pub fn repo_sync(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((flags, root))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    run(service, session, spec, flags, None, &mut |_| {
        Mutation::RepoSync(RepoSyncInput { root: root.clone() })
    })
}

pub fn operation_resume(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, operation_id) = match operation(session, spec, args) {
        Ok(values) => values,
        Err(out) => return out,
    };
    run(
        service,
        session,
        spec,
        flags,
        Some(operation_id),
        &mut |_| {
            Mutation::OperationResume(OperationResumeInput {
                root: root.clone(),
                operation_id,
            })
        },
    )
}

/// C2's confirmed flow: `--prepare`, `--confirm`, or consent at a terminal.
pub fn operation_abandon(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, operation_id) = match operation(session, spec, args) {
        Ok(values) => values,
        Err(out) => return out,
    };
    run(service, session, spec, flags, None, &mut |_| {
        Mutation::OperationAbandon(OperationAbandonInput {
            root: root.clone(),
            operation_id,
        })
    })
}

/// The flags, the root and the operation of a verb that names one.
pub(crate) fn operation(
    session: &Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Result<(MutationFlags, PathBuf, OperationId), Output> {
    let flags = admin::flags(session, spec, args)?;
    let root = admin::mutation_root(session, spec, args, flags.request_id)?;
    let operation_id = operation_id(session, spec, args, flags.request_id)?;
    Ok((flags, root, operation_id))
}

/// The operation `--operation-id` names. A malformed ID is `invalid_id`,
/// with the request named. Shared by `conflict resolve`, whose input is read
/// between the flags and the selectors.
pub(crate) fn operation_id(
    session: &Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
    request_id: Option<RequestId>,
) -> Result<OperationId, Output> {
    OperationId::parse(
        args.get_one::<String>("operation-id")
            .expect("required operation selector"),
    )
    .map_err(|_| {
        mutate::refusal(
            session,
            &admin::name(spec),
            request_id,
            ResultCode::InvalidId,
            None,
        )
    })
}

/// Runs the mutation through C2's driver, with its bounded retry (R-23),
/// and renders the result. `named` is the operation the verb names, for the
/// conflict read human output sometimes adds (`seen`): an `operation resume`
/// or a `conflict resolve`. Shared by `comment add` and `conflict resolve`,
/// which take input.
pub(crate) fn run(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    flags: MutationFlags,
    named: Option<OperationId>,
    build: &mut dyn FnMut(&Extras) -> Mutation,
) -> Output {
    let driven = mutate::drive(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        build,
        &mut std::thread::sleep,
    );
    mutate::finish(
        session.json,
        driven,
        |envelope| render::prepare_output(false, envelope),
        |envelope, supplied| {
            // An `operation resume` that continued a promotion or a closure.
            if continued_a_lifecycle(envelope) {
                return human_lifecycle::output(envelope, supplied);
            }
            let seen = seen(service, envelope, named);
            human_collaboration::output(envelope, supplied, &seen)
        },
    )
}

/// Whether the result is that of a promotion or a closure an `operation
/// resume` continued: its data is the lifecycle's, or a branch record's, of
/// a closure or of a pull-request promotion, or a cleanup's.
pub(crate) fn continued_a_lifecycle(envelope: &Envelope<MutationDataDto>) -> bool {
    matches!(
        envelope.data,
        Some(
            MutationDataDto::Lifecycle(_)
                | MutationDataDto::PullRequestClosure(_)
                | MutationDataDto::PullRequestPromotion(_)
                | MutationDataDto::ContextCleanup(_)
        )
    )
}

/// What human output needs that the envelope does not say, from the
/// conflict read. When the result is one that needs it (`wants_conflict`)
/// and the read fails, nothing is added: the result is then the one the
/// JSON mode gives.
fn seen(
    service: &RepositoryService,
    envelope: &Envelope<MutationDataDto>,
    named: Option<OperationId>,
) -> Seen {
    let (Some(operation), Some(root)) = (named, envelope.scope.repository.as_deref()) else {
        return Seen::default();
    };
    if stopped_after_write(envelope) {
        return Seen {
            stopped_after_write: Some(operation.to_string()),
            ..Seen::default()
        };
    }
    if !wants_conflict(envelope) {
        return Seen::default();
    }
    service
        .resolve_repository(Path::new(root))
        .and_then(|repo| service.show_conflict(&repo, operation))
        .map_or_else(
            |_| Seen::default(),
            |conflict| {
                observed(
                    envelope,
                    conflict.historical,
                    conflict.request_id.as_deref(),
                    conflict.item_id,
                )
            },
        )
}

/// Whether a `conflict resolve` failed on the file system after it wrote a
/// path: `internal_error`, a durable write recorded and no conflict data.
/// `conflict show` of the operation then reads `retry_resolution`; no
/// recovery action names it, so human output points there (decision 8).
fn stopped_after_write(envelope: &Envelope<MutationDataDto>) -> bool {
    envelope.command == human_collaboration::RESOLVE
        && envelope.code == ResultCode::InternalError
        && envelope.effects.is_durable()
        && !matches!(
            &envelope.data,
            Some(MutationDataDto::ConflictResolution(
                ConflictResolutionMutationDto {
                    conflict: Some(_),
                    ..
                }
            ))
        )
}

/// Whether human output of this result looks at the conflict:
/// - an `operation resume` refused for another request, whose resolution
///   may be superseded (design, Resume);
/// - a `conflict resolve` refused as `external_change`, where the attempt's
///   written paths may have been edited by hand;
/// - a `conflict resolve` whose continuation met a deleted remote branch,
///   whose item its envelope does not name.
///
/// A `conflict resolve` that answers `original_request_required` needs no
/// read: it answers that only when the attempt's written paths changed.
fn wants_conflict(envelope: &Envelope<MutationDataDto>) -> bool {
    match (envelope.command.as_str(), envelope.code) {
        ("operation resume", ResultCode::OriginalRequestRequired) => {
            original_request(envelope).is_some()
        }
        (
            human_collaboration::RESOLVE,
            ResultCode::ExternalChange | ResultCode::RemoteBranchDeleted,
        ) => true,
        _ => false,
    }
}

/// What the conflict read of a result that `wants_conflict` adds: the
/// conflict's `historical` flag (R-39), the request whose attempt is
/// unfinished, and its item.
fn observed(
    envelope: &Envelope<MutationDataDto>,
    historical: bool,
    attempt: Option<&str>,
    item: Option<String>,
) -> Seen {
    Seen {
        supersedable: original_request(envelope)
            .is_some_and(|request| supersedable(historical, attempt, request)),
        written: envelope.code == ResultCode::ExternalChange && historical,
        item: item.filter(|_| envelope.code == ResultCode::RemoteBranchDeleted),
        ..Seen::default()
    }
}

/// The other request an `original_request_required` names.
fn original_request(envelope: &Envelope<MutationDataDto>) -> Option<&str> {
    if envelope.code != ResultCode::OriginalRequestRequired {
        return None;
    }
    human_collaboration::other_requests(envelope)
        .next()
        .map(|(_, request)| request)
}

/// Whether a conflict whose unfinished attempt is `attempt`'s, and has
/// written paths when `historical` (R-39), is the resolution of `request`.
fn supersedable(historical: bool, attempt: Option<&str>, request: &str) -> bool {
    historical && attempt == Some(request)
}

pub(crate) fn authoring_kind(kind: ItemDtoKind) -> AuthoringKind {
    match kind {
        ItemDtoKind::Document => AuthoringKind::Document,
        ItemDtoKind::Ticket => AuthoringKind::Ticket,
    }
}

#[cfg(test)]
#[path = "collaboration_tests.rs"]
mod tests;
