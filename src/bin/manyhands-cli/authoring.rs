use std::path::PathBuf;

use clap::ArgMatches;
use manyhands::canonical::{
    ItemId, is_valid_identity, is_valid_queue,
    metadata::{MetadataKind, MetadataVerb},
};
use manyhands::repository::{
    DocumentCreateInput, DocumentDraft, DocumentMoveInput, DocumentRepairInput, DocumentSaveInput,
    FolderCreateInput, IndexRebuildInput, IndexRefreshInput, ItemDtoKind, Mutation,
    RelationshipWrite, RepositoryService, RequestId, TicketCreateInput, TicketDraft,
    TicketFieldsWrite, TicketRepairInput, TicketSaveInput, TicketSlugAssignInput,
};
use manyhands::results::ResultCode;

use crate::{
    admin,
    catalog::CommandSpec,
    fill::{self, DocumentFields, TicketFields},
    input::{InputError, ListChange, Tristate},
    mutate::{self, Session},
    render::Output,
};

pub fn index_refresh(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    root_only(service, session, spec, args, |root| {
        Mutation::IndexRefresh(IndexRefreshInput { root })
    })
}

pub fn index_rebuild(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    root_only(service, session, spec, args, |root| {
        Mutation::IndexRebuild(IndexRebuildInput { root })
    })
}

fn root_only(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
    build: impl Fn(PathBuf) -> Mutation,
) -> Output {
    let (flags, root) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((flags, root))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| build(root.clone()),
        &mut std::thread::sleep,
    )
}

pub fn folder_create(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, path, root) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let path = (|| {
            object.only(&["path"])?;
            object.string("path")
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((flags, path, root))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::FolderCreate(FolderCreateInput {
                root: root.clone(),
                path: path.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}

pub fn document_repair(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    repair(
        service,
        session,
        spec,
        args,
        |root, path, observation, source| {
            Mutation::DocumentRepair(DocumentRepairInput {
                root,
                path,
                observation,
                source,
            })
        },
    )
}

pub fn ticket_repair(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    repair(
        service,
        session,
        spec,
        args,
        |root, path, observation, source| {
            Mutation::TicketRepair(TicketRepairInput {
                root,
                path,
                observation,
                source,
            })
        },
    )
}

fn repair(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
    build: impl Fn(PathBuf, PathBuf, String, String) -> Mutation,
) -> Output {
    let (flags, root, path, observation, source) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (path, observation, source) = (|| {
            object.only(&["path", "observation", "source"])?;
            Ok((
                PathBuf::from(object.string("path")?),
                object.string("observation")?,
                object.string("source")?,
            ))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((flags, root, path, observation, source))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            build(
                root.clone(),
                path.clone(),
                observation.clone(),
                source.clone(),
            )
        },
        &mut std::thread::sleep,
    )
}

pub fn document_create(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, id, path, draft, metadata) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (id, path, draft, metadata) = (|| {
            object.only(&["item_id", "path", "title", "body", "metadata"])?;
            let id = ulid(object.string("item_id")?, "item_id")?;
            Ok((
                id,
                PathBuf::from(object.string("path")?),
                DocumentDraft {
                    title: object.string("title")?,
                    body: object.string("body")?,
                },
                object.metadata(MetadataKind::Document, MetadataVerb::Create)?,
            ))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((flags, root, id, path, draft, metadata))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::DocumentCreate(DocumentCreateInput {
                root: root.clone(),
                id: id.clone(),
                path: path.clone(),
                draft: draft.clone(),
                metadata: metadata.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}

/// A canonical ULID read from the input field `field`. A malformed one is
/// `invalid_input`, naming the field and never the value; `invalid_id` is
/// for flags. Shared by every verb whose input carries an ID.
pub(crate) fn ulid(text: String, field: &'static str) -> Result<ItemId, InputError> {
    text.parse::<ItemId>()
        .map_err(|_| InputError::InvalidValue {
            field,
            allowed: &["a canonical ULID"],
        })
}

/// The item `--id` names. A malformed ID is `invalid_id`, with the request
/// named. Shared by every verb that selects an item with `--id`.
pub(crate) fn item_id(
    session: &Session,
    spec: &CommandSpec,
    args: &ArgMatches,
    request_id: Option<RequestId>,
) -> Result<ItemId, Output> {
    args.get_one::<String>("id")
        .expect("required item ID")
        .parse::<ItemId>()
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

pub fn document_save(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, id, observation, draft, metadata) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (observation, fields, metadata) = (|| {
            object.only(&["observation", "title", "body", "metadata"])?;
            Ok((
                object.string("observation")?,
                DocumentFields {
                    title: object.optional_string("title")?,
                    body: object.optional_string("body")?,
                },
                object.metadata(MetadataKind::Document, MetadataVerb::Save)?,
            ))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        let id = item_id(session, spec, args, flags.request_id)?;
        // Fill once per invocation, before the driver. Replays retain the
        // caller's observation and bounded retries reuse this complete draft.
        let draft = if fill::needs_read_document(&fields) {
            let (repo, item) = fill::read_item(
                service,
                session,
                spec,
                &root,
                &id,
                ItemDtoKind::Document,
                flags.request_id,
            )?;
            fill::document_draft(fields, Some(&item))
                .map_err(|_| fill::item_not_found(session, spec, &repo, &id, flags.request_id))?
        } else {
            fill::document_draft(fields, None)
                .ok()
                .expect("both document fields are present")
        };
        Ok((flags, root, id, observation, draft, metadata))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::DocumentSave(DocumentSaveInput {
                root: root.clone(),
                id: id.clone(),
                observation: Some(observation.clone()),
                draft: draft.clone(),
                metadata: metadata.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}

pub fn document_move(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, id, observation, destination_path, destination_observation) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (observation, path, destination_observation) = (|| {
            object.only(&["observation", "destination_path", "destination_observation"])?;
            Ok((
                object.string("observation")?,
                PathBuf::from(object.string("destination_path")?),
                object.string("destination_observation")?,
            ))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        let id = item_id(session, spec, args, flags.request_id)?;
        Ok((flags, root, id, observation, path, destination_observation))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::DocumentMove(DocumentMoveInput {
                root: root.clone(),
                id: id.clone(),
                observation: Some(observation.clone()),
                destination_path: destination_path.clone(),
                destination_observation: destination_observation.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}

#[cfg(test)]
#[path = "authoring_tests.rs"]
mod tests;

pub fn ticket_create(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, id, draft, deps, parent, initials, metadata, field_writes) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (id, draft, deps, parent, initials, metadata, field_writes) = (|| {
            object.only(&[
                "item_id", "title", "type", "status", "body", "project", "team", "deps", "parent",
                "initials", "metadata", "queue", "priority", "assignee",
            ])?;
            let id = ulid(object.string("item_id")?, "item_id")?;
            let draft = TicketDraft {
                title: object.string("title")?,
                ticket_type: object.string("type")?,
                status: object.string("status")?,
                body: object.optional_string("body")?.unwrap_or_default(),
                project: object.optional_string("project")?,
                team: object.optional_string("team")?,
            };
            let deps = match object.tristate_list("deps")? {
                ListChange::Missing | ListChange::Null => Vec::new(),
                ListChange::Value(values) => values,
            };
            let parent = match object.tristate("parent")? {
                Tristate::Missing | Tristate::Null => None,
                Tristate::Value(value) => Some(value),
            };
            let metadata = object.metadata(MetadataKind::Ticket, MetadataVerb::Create)?;
            let field_writes = TicketFieldsWrite {
                queue: queue_write(object.optional_string("queue")?.map(Tristate::Value))?,
                priority: object
                    .optional_priority("priority")?
                    .map_or(RelationshipWrite::Unchanged, RelationshipWrite::Set),
                assignee: assignee_write(object.optional_string("assignee")?.map(Tristate::Value))?,
            };
            Ok((
                id,
                draft,
                deps,
                parent,
                object.optional_string("initials")?,
                metadata,
                field_writes,
            ))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((
            flags,
            root,
            id,
            draft,
            deps,
            parent,
            initials,
            metadata,
            field_writes,
        ))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::TicketCreate(TicketCreateInput {
                root: root.clone(),
                id: id.clone(),
                draft: draft.clone(),
                deps: deps.clone(),
                parent: parent.clone(),
                initials: initials.clone(),
                metadata: metadata.clone(),
                fields: field_writes.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}

pub fn ticket_save(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, id, observation, draft, deps, parent, metadata, field_writes) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (observation, fields, deps, parent, metadata, field_writes) = (|| {
            object.only(&[
                "observation",
                "title",
                "type",
                "status",
                "body",
                "project",
                "team",
                "deps",
                "parent",
                "metadata",
                "queue",
                "priority",
                "assignee",
            ])?;
            let observation = object.string("observation")?;
            let fields = TicketFields {
                title: object.optional_string("title")?,
                ticket_type: object.optional_string("type")?,
                status: object.optional_string("status")?,
                body: object.optional_string("body")?,
                project: object.tristate("project")?,
                team: object.tristate("team")?,
            };
            let deps = match object.tristate_list("deps")? {
                ListChange::Missing => RelationshipWrite::Unchanged,
                ListChange::Null => RelationshipWrite::Clear,
                ListChange::Value(values) if values.is_empty() => RelationshipWrite::Clear,
                ListChange::Value(values) => RelationshipWrite::Set(values),
            };
            let parent = match object.tristate("parent")? {
                Tristate::Missing => RelationshipWrite::Unchanged,
                Tristate::Null => RelationshipWrite::Clear,
                Tristate::Value(value) => RelationshipWrite::Set(value),
            };
            let metadata = object.metadata(MetadataKind::Ticket, MetadataVerb::Save)?;
            let field_writes = TicketFieldsWrite {
                queue: queue_write(Some(object.tristate("queue")?))?,
                priority: object.tristate_priority("priority")?,
                assignee: assignee_write(Some(object.tristate("assignee")?))?,
            };
            Ok((observation, fields, deps, parent, metadata, field_writes))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        let id = item_id(session, spec, args, flags.request_id)?;
        // Relationships remain library patches. Only the six draft fields are
        // filled, once before the retry driver; retain the caller's observation.
        let draft = if fill::needs_read_ticket(&fields) {
            let (repo, item) = fill::read_item(
                service,
                session,
                spec,
                &root,
                &id,
                ItemDtoKind::Ticket,
                flags.request_id,
            )?;
            fill::ticket_draft(fields, Some(&item))
                .map_err(|_| fill::item_not_found(session, spec, &repo, &id, flags.request_id))?
        } else {
            fill::ticket_draft(fields, None)
                .ok()
                .expect("all six ticket fields are present")
        };
        Ok((
            flags,
            root,
            id,
            observation,
            draft,
            deps,
            parent,
            metadata,
            field_writes,
        ))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::TicketSave(TicketSaveInput {
                root: root.clone(),
                id: id.clone(),
                observation: observation.clone(),
                draft: draft.clone(),
                deps: deps.clone(),
                parent: parent.clone(),
                metadata: metadata.clone(),
                fields: field_writes.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}

/// What a `queue` input does: a value that is not a queue name is refused
/// here, so human output names the field and its form.
fn queue_write(value: Option<Tristate>) -> Result<RelationshipWrite<String>, InputError> {
    field_write(
        "queue",
        "text that is not empty and holds no control character",
        is_valid_queue,
        value,
    )
}

/// What an `assignee` input does, as `queue_write` does for a queue.
fn assignee_write(value: Option<Tristate>) -> Result<RelationshipWrite<String>, InputError> {
    field_write(
        "assignee",
        "a name and an email address, as `Name <name@example.com>`",
        is_valid_identity,
        value,
    )
}

fn field_write(
    field: &'static str,
    form: &'static str,
    valid: fn(&str) -> bool,
    value: Option<Tristate>,
) -> Result<RelationshipWrite<String>, InputError> {
    match value {
        None | Some(Tristate::Missing) => Ok(RelationshipWrite::Unchanged),
        Some(Tristate::Null) => Ok(RelationshipWrite::Clear),
        Some(Tristate::Value(value)) if valid(&value) => Ok(RelationshipWrite::Set(value)),
        Some(Tristate::Value(_)) => Err(InputError::InvalidForm { field, form }),
    }
}

pub fn ticket_slug_assign(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    let (flags, root, id, observation, initials) = match (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let (observation, initials) = (|| {
            object.only(&["observation", "initials"])?;
            Ok((
                object.string("observation")?,
                object.optional_string("initials")?,
            ))
        })()
        .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        let id = item_id(session, spec, args, flags.request_id)?;
        Ok((flags, root, id, observation, initials))
    })() {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| {
            Mutation::TicketSlugAssign(TicketSlugAssignInput {
                root: root.clone(),
                id: id.clone(),
                observation: observation.clone(),
                initials: initials.clone(),
            })
        },
        &mut std::thread::sleep,
    )
}
