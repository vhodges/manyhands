//! The factory's definition writes: `agent add`, `agent save`, `queue add` and
//! `queue save`. Each reads one JSON input object, closed at every level
//! (an unknown member is refused, nested ones included), and hands it to the
//! boundary; the generic mutation renderer prints the answer.

use std::path::PathBuf;

use clap::ArgMatches;
use manyhands::factory::{AgentFields, AgentPatch, MetadataPair, TakeInput};
use manyhands::repository::{
    AgentAddInput, AgentSaveInput, Mutation, QueueAddInput, QueueSaveInput, RepositoryService,
};

use crate::{
    admin,
    catalog::CommandSpec,
    input::{InputError, InputObject, ListChange, Tristate},
    mutate::{self, Session},
    render::Output,
};

pub fn agent_add(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    write(
        service,
        session,
        spec,
        args,
        &["name", "harness", "model", "may_set", "take", "body"],
        |object| {
            Ok(AgentFields {
                name: object.string("name")?,
                harness: object.string("harness")?,
                model: object.optional_string("model")?,
                may_set: object.optional_string_list("may_set")?,
                take: take(object)?.ok_or(InputError::Missing("take"))?,
                body: object.string("body")?,
            })
        },
        |root, agent| Mutation::AgentAdd(AgentAddInput { root, agent }),
    )
}

pub fn agent_save(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    write(
        service,
        session,
        spec,
        args,
        &[
            "name",
            "observation",
            "harness",
            "model",
            "may_set",
            "take",
            "body",
        ],
        |object| {
            Ok((
                object.string("name")?,
                object.string("observation")?,
                AgentPatch {
                    harness: object.optional_string("harness")?,
                    // Absent leaves the member as the file has it; null
                    // removes it.
                    model: match object.tristate("model")? {
                        Tristate::Missing => None,
                        Tristate::Null => Some(None),
                        Tristate::Value(model) => Some(Some(model)),
                    },
                    may_set: match object.tristate_list("may_set")? {
                        ListChange::Missing => None,
                        ListChange::Null => Some(None),
                        ListChange::Value(list) => Some(Some(list)),
                    },
                    take: take(object)?,
                    body: object.optional_string("body")?,
                },
            ))
        },
        |root, (name, observation, patch)| {
            Mutation::AgentSave(AgentSaveInput {
                root,
                name,
                observation,
                patch,
            })
        },
    )
}

pub fn queue_add(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    write(
        service,
        session,
        spec,
        args,
        &["name", "owner"],
        |object| Ok((object.string("name")?, object.string("owner")?)),
        |root, (name, owner)| Mutation::QueueAdd(QueueAddInput { root, name, owner }),
    )
}

pub fn queue_save(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
) -> Output {
    write(
        service,
        session,
        spec,
        args,
        &["name", "owner"],
        |object| Ok((object.string("name")?, object.string("owner")?)),
        |root, (name, owner)| Mutation::QueueSave(QueueSaveInput { root, name, owner }),
    )
}

/// The input of a definition write: the members `only` names, read by
/// `read_fields` and built into the mutation by `build`.
fn write<T: Clone>(
    service: &RepositoryService,
    session: &mut Session,
    spec: &'static CommandSpec,
    args: &ArgMatches,
    only: &[&str],
    read_fields: impl FnOnce(&InputObject) -> Result<T, InputError>,
    build: impl Fn(PathBuf, T) -> Mutation,
) -> Output {
    let result = (|| {
        let flags = admin::flags(session, spec, args)?;
        let object = admin::input_object(session, spec, args, flags.request_id)?;
        let fields = object
            .only(only)
            .and_then(|()| read_fields(&object))
            .map_err(|e| admin::input_failure(session, spec, flags.request_id, e))?;
        let root = admin::mutation_root(session, spec, args, flags.request_id)?;
        Ok((flags, fields, root))
    })();
    let (flags, fields, root) = match result {
        Ok(values) => values,
        Err(out) => return out,
    };
    mutate::run(
        service,
        session,
        spec,
        flags,
        mutate::RETRYING,
        &mut |_| build(root.clone(), fields.clone()),
        &mut std::thread::sleep,
    )
}

/// The `take` alternatives, when the input gives them: an array of closed
/// objects whose members are the conditions of Cycle 04 K-4, none required.
fn take(object: &InputObject) -> Result<Option<Vec<TakeInput>>, InputError> {
    object
        .optional_object_array("take")?
        .map(|alternatives| alternatives.iter().map(alternative).collect())
        .transpose()
}

fn alternative(object: &InputObject) -> Result<TakeInput, InputError> {
    object.only(&[
        "queue",
        "status",
        "type",
        "project",
        "team",
        "assignee",
        "no_assignee",
        "priority",
        "readiness",
        "metadata",
        "person_commented_since",
        "changed_since",
    ])?;
    Ok(TakeInput {
        queue: object.optional_string_list("queue")?,
        status: object.optional_string_list("status")?,
        ticket_type: object.optional_string_list("type")?,
        project: object.optional_string_list("project")?,
        team: object.optional_string_list("team")?,
        assignee: object.optional_string_list("assignee")?,
        no_assignee: object.optional_bool("no_assignee")?,
        priority: object.optional_integer_list("priority")?,
        readiness: object.optional_string("readiness")?,
        metadata: object
            .optional_object_array("metadata")?
            .map(|pairs| pairs.iter().map(pair).collect())
            .transpose()?,
        person_commented_since: object.optional_bool("person_commented_since")?,
        changed_since: object.optional_string("changed_since")?,
    })
}

/// One `{key, value}` pair of a `metadata` condition.
fn pair(object: &InputObject) -> Result<MetadataPair, InputError> {
    object.only(&["key", "value"])?;
    Ok(MetadataPair {
        key: object.string("key")?,
        value: object.scalar("value")?,
    })
}
