//! `agent add`, `agent save`, `queue add` and `queue save`: one call of
//! `write_definition`, which commits one definition file to the primary
//! branch and publishes nothing (Cycle 04, design Part D).
//!
//! **Before acceptance** (a refusal keeps no record): the setup gate, which
//! the boundary applies; then `prepare`: the root resolved, the input
//! checked for form (`invalid_input`), and the configuration committed at
//! HEAD read without the lease, which answers `pull_request_mode` for a
//! repository that works by pull requests. A configuration that cannot be
//! read or does not parse is not answered here: the domain step answers
//! `invalid_configuration` under the lease, where it also asks the mode
//! again.
//!
//! **The domain step owns its recovery.** It finds its own commit from Git
//! (the acceptance position bounds the search) and reads its approval from
//! the store, so this binding re-enters every accepted request by calling it
//! again under the recorded operation ID, whatever the row says: the
//! operation's completed row never tells whether its work was done, and the
//! step answers a completed row from Git and the store alone
//! (`EndedWithoutCheckpoint::SaysNothing`).
//!
//! **A refusal that ends the operation finishes the request.** The step
//! discards its row before it answers one: nothing of the write is left, and
//! the answer is the request's last word, kept for the same request sent
//! again (K-8's "kept" rows). Every other stop leaves the record to the
//! journal row's own say, as the other writes do.

use std::path::{Path, PathBuf};

use crate::{
    canonical::{self, Integration},
    factory::{
        AgentFields, AgentPatch, DefinitionWrite, MetadataValue, TakeInput, check_definition_form,
    },
    results::{Effects, ResultCode, Scope},
};

use super::{
    super::{
        super::{
            DefinitionWriteOutcome, DefinitionWriteRequest, OperationFamily, RepositoryError,
            RepositoryErrorKind, RepositoryService,
            recovery::{JournalRow, LocalStep, PendingOperation},
        },
        command::Command,
        dto::{DefinitionWriteMutationDto, MutationDataDto},
        evidence::Position,
        identity::{FieldValue, IntentDigestBuilder},
        outcome::{self, SaveReport},
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Ran, Standing, resolve_root,
};

/// The input of `agent add`: a whole agent.
#[derive(Clone)]
pub struct AgentAddInput {
    pub root: PathBuf,
    pub agent: AgentFields,
}

/// The input of `agent save`: what is to change in an agent file, and the
/// digest of the file as the caller read it.
#[derive(Clone)]
pub struct AgentSaveInput {
    pub root: PathBuf,
    pub name: String,
    pub observation: String,
    pub patch: AgentPatch,
}

/// The input of `queue add`: a queue and its owner.
#[derive(Clone)]
pub struct QueueAddInput {
    pub root: PathBuf,
    pub name: String,
    pub owner: String,
}

/// The input of `queue save`: the owner of a queue the workflow has.
#[derive(Clone)]
pub struct QueueSaveInput {
    pub root: PathBuf,
    pub name: String,
    pub owner: String,
}

/// The binding of the four definition writes.
pub(crate) struct DefinitionWriteBinding {
    root: PathBuf,
    write: DefinitionWrite,
}

impl From<AgentAddInput> for DefinitionWriteBinding {
    fn from(input: AgentAddInput) -> Self {
        let AgentAddInput { root, agent } = input;
        Self {
            root,
            write: DefinitionWrite::AgentAdd(agent),
        }
    }
}

impl From<AgentSaveInput> for DefinitionWriteBinding {
    fn from(input: AgentSaveInput) -> Self {
        let AgentSaveInput {
            root,
            name,
            observation,
            patch,
        } = input;
        Self {
            root,
            write: DefinitionWrite::AgentSave {
                name,
                observation,
                patch,
            },
        }
    }
}

impl From<QueueAddInput> for DefinitionWriteBinding {
    fn from(input: QueueAddInput) -> Self {
        let QueueAddInput { root, name, owner } = input;
        Self {
            root,
            write: DefinitionWrite::QueueAdd { name, owner },
        }
    }
}

impl From<QueueSaveInput> for DefinitionWriteBinding {
    fn from(input: QueueSaveInput) -> Self {
        let QueueSaveInput { root, name, owner } = input;
        Self {
            root,
            write: DefinitionWrite::QueueSave { name, owner },
        }
    }
}

/// The configuration committed at the repository's HEAD, when there is one
/// that reads and parses. Nothing is said of a configuration that does not:
/// the domain step answers for it.
fn committed_configuration(git: &git2::Repository) -> Option<canonical::RepositoryConfig> {
    let tree = git.head().ok()?.peel_to_commit().ok()?.tree().ok()?;
    let entry = tree.get_path(Path::new(canonical::CONFIG_PATH)).ok()?;
    let blob = git.find_blob(entry.id()).ok()?;
    canonical::parse_repository_config(std::str::from_utf8(blob.content()).ok()?).ok()
}

/// Whether a refusal of the domain step ends the operation, with the
/// request's answer final (K-8's "kept" rows): the write was refused for
/// what the repository, its configuration or the input said, and sending
/// the same request again would ask the same of the same.
const fn refuses_for_good(kind: RepositoryErrorKind) -> bool {
    match kind {
        RepositoryErrorKind::InvalidConfiguration
        | RepositoryErrorKind::PullRequestMode
        | RepositoryErrorKind::WrongCheckedOutBranch
        | RepositoryErrorKind::DetachedHead
        | RepositoryErrorKind::DirtyWorktree
        | RepositoryErrorKind::OccupiedItemPath
        | RepositoryErrorKind::PathNotFound
        | RepositoryErrorKind::InvalidItemSource
        | RepositoryErrorKind::ExternalChange
        | RepositoryErrorKind::InvalidIdentity => true,
        RepositoryErrorKind::InvalidSharedKeyMetadata
        | RepositoryErrorKind::InvalidSharedKeySourcePath
        | RepositoryErrorKind::SharedKeyRegistryUnavailable
        | RepositoryErrorKind::SharedKeyMaterialPending
        | RepositoryErrorKind::InvalidPath
        | RepositoryErrorKind::InaccessibleRepository
        | RepositoryErrorKind::NotRepository
        | RepositoryErrorKind::BareRepository
        | RepositoryErrorKind::ConflictedWorktree
        | RepositoryErrorKind::InvalidPublicationRemote
        | RepositoryErrorKind::UnavailablePublicationRemote
        | RepositoryErrorKind::SelectedRemoteRemoval
        | RepositoryErrorKind::RemoteNameConflict
        | RepositoryErrorKind::RegistryRefreshPending
        | RepositoryErrorKind::RepositoryNotRegistered
        | RepositoryErrorKind::IndexUnavailable
        | RepositoryErrorKind::RepositoryBusy
        | RepositoryErrorKind::OperationMismatch
        | RepositoryErrorKind::OperationAbandoned
        | RepositoryErrorKind::RecoveryRequired
        | RepositoryErrorKind::DirtyConfigurationPath
        | RepositoryErrorKind::RepositoryNotEnabled
        | RepositoryErrorKind::MissingAuthoringTarget
        | RepositoryErrorKind::MismatchedAuthoringContext
        | RepositoryErrorKind::NotRepairable
        | RepositoryErrorKind::AmbiguousIdentity
        | RepositoryErrorKind::TicketClosed
        | RepositoryErrorKind::RollbackIncomplete
        | RepositoryErrorKind::Io
        | RepositoryErrorKind::Sqlite
        | RepositoryErrorKind::Git
        | RepositoryErrorKind::InjectedFailure
        | RepositoryErrorKind::PublicationSettingDiffers => false,
    }
}

/// Whether the row says that the write's commit was made and the operation
/// has not ended: a change that no effect shows, with work remaining.
pub(crate) fn committed_and_unfinished(journal: Option<&JournalRow>) -> bool {
    match journal {
        Some(JournalRow::Pending(PendingOperation::Local { state: _, step })) => {
            step.is_some_and(|step| step.is(LocalStep::DefinitionCommitted))
        }
        Some(
            JournalRow::Absent
            | JournalRow::Pending(
                PendingOperation::Remote { phase: _ } | PendingOperation::KeyMaterial { phase: _ },
            )
            | JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            },
        )
        | None => false,
    }
}

/// A list of text as the digest takes it.
fn texts(list: &[String]) -> Vec<&str> {
    list.iter().map(String::as_str).collect()
}

/// The `take` alternatives as one text the intent digest is made from: every
/// condition each alternative gives, in a fixed order, so that a condition
/// given as an empty list differs from one not given.
fn take_text(take: &[TakeInput]) -> String {
    use serde_json::{Map, Value, json};
    let alternatives = take
        .iter()
        .map(|alternative| {
            let TakeInput {
                queue,
                status,
                ticket_type,
                project,
                team,
                assignee,
                no_assignee,
                priority,
                readiness,
                metadata,
                person_commented_since,
                changed_since,
            } = alternative;
            let mut object = Map::new();
            let mut put = |key: &str, value: Option<Value>| {
                if let Some(value) = value {
                    object.insert(key.to_owned(), value);
                }
            };
            put("queue", queue.as_ref().map(|list| json!(list)));
            put("status", status.as_ref().map(|list| json!(list)));
            put("type", ticket_type.as_ref().map(|list| json!(list)));
            put("project", project.as_ref().map(|list| json!(list)));
            put("team", team.as_ref().map(|list| json!(list)));
            put("assignee", assignee.as_ref().map(|list| json!(list)));
            put("no_assignee", no_assignee.map(|flag| json!(flag)));
            put("priority", priority.as_ref().map(|list| json!(list)));
            put("readiness", readiness.as_ref().map(|text| json!(text)));
            put(
                "metadata",
                metadata.as_ref().map(|pairs| {
                    Value::Array(
                        pairs
                            .iter()
                            .map(|pair| {
                                json!({
                                    "key": pair.key,
                                    "value": match &pair.value {
                                        MetadataValue::Text(text) => json!(text),
                                        MetadataValue::Integer(number) => json!(number),
                                        MetadataValue::Boolean(flag) => json!(flag),
                                    },
                                })
                            })
                            .collect(),
                    )
                }),
            );
            put(
                "person_commented_since",
                person_commented_since.map(|flag| json!(flag)),
            );
            put(
                "changed_since",
                changed_since.as_ref().map(|text| json!(text)),
            );
            Value::Object(object)
        })
        .collect();
    let mut text = Value::Array(alternatives);
    // `preserve_order` is turned on by another dependency in some builds:
    // the digest must not depend on which.
    text.sort_all_objects();
    text.to_string()
}

impl DefinitionWriteBinding {
    /// The one domain call, under the recorded operation ID, and what it
    /// came to.
    fn call(&self, service: &RepositoryService, accepted: &Accepted) -> Ran {
        let root = accepted.root();
        // The position was taken from the primary's tip, and a record of
        // this command always holds one.
        let Some(accepted_at) = accepted.position.base_oid else {
            return Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::Unconfirmed,
            };
        };
        let result = service.write_definition(DefinitionWriteRequest {
            root: root.clone(),
            write: self.write.clone(),
            operation_id: accepted.operation_id,
            accepted_at,
        });
        match result {
            Ok(outcome) => Self::written(&outcome),
            Err(error) => self.stopped(service, accepted, &root, error),
        }
    }

    /// The answer of a write that was made, or found made, or that changed
    /// nothing.
    fn written(outcome: &DefinitionWriteOutcome) -> Ran {
        let (code, effects) = SaveReport::Saved {
            claimed: outcome.commit_oid,
            discovered: !outcome.discovery_pending,
        }
        .result(outcome.commit_oid);
        Ran {
            answer: Answer {
                effects,
                ..Answer::stopped(code)
            }
            .with_data(MutationDataDto::DefinitionWrite(
                DefinitionWriteMutationDto::of(outcome),
            )),
            // The commit is made and the index owes its hand-off: the same
            // request completes it.
            standing: if outcome.discovery_pending {
                Standing::Owed
            } else {
                Standing::Final
            },
        }
    }

    /// The answer of a write that stopped with an error. Only its kind is
    /// read: its text can hold a path.
    fn stopped(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        root: &Path,
        error: RepositoryError,
    ) -> Ran {
        let blocker = error.blocker().cloned();
        let reason = error.busy_reason();
        let code = match error.kind {
            // The identity is the repository's, and no part of the input.
            RepositoryErrorKind::InvalidIdentity => ResultCode::IdentityRequired,
            kind => outcome::repository_error_code(kind),
        };
        let journal = accepted.journal_row(service);
        let committed = committed_and_unfinished(journal.as_ref());
        // The domain discards its row before it answers a refusal that ends
        // the operation; a row that is in flight, or that cannot be read,
        // leaves the record to be continued.
        // Only a row the domain discarded reads as absent: a completed one is
        // a write that was made, and its record is not finished with a refusal.
        let ends = refuses_for_good(error.kind) && matches!(journal, Some(JournalRow::Absent));
        Ran {
            answer: Answer {
                local_change: committed,
                ..Answer::stopped(code)
            }
            .naming(service, root, blocker.as_ref())
            .held_back_by(reason),
            standing: if ends {
                Standing::Final
            } else {
                Standing::Stopped { journal }
            },
        }
    }
}

impl Binding for DefinitionWriteBinding {
    fn command(&self) -> Command {
        match self.write {
            DefinitionWrite::AgentAdd(_) => Command::AgentAdd,
            DefinitionWrite::AgentSave { .. } => Command::AgentSave,
            DefinitionWrite::QueueAdd { .. } => Command::QueueAdd,
            DefinitionWrite::QueueSave { .. } => Command::QueueSave,
        }
    }

    /// The step records a checkpoint only on a row that made its commit,
    /// and its completed row without one is a write that changed nothing.
    /// Neither says what a retry is to do: the step reads Git and the store
    /// for itself, so the record is kept and the step called again.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::SaysNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    /// The agent's or the queue's name.
    fn target(&self) -> String {
        match &self.write {
            DefinitionWrite::AgentAdd(AgentFields { name, .. })
            | DefinitionWrite::AgentSave { name, .. }
            | DefinitionWrite::QueueAdd { name, .. }
            | DefinitionWrite::QueueSave { name, .. } => name.clone(),
        }
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with.
            root: _,
            write,
        } = self;
        match write {
            DefinitionWrite::AgentAdd(AgentFields {
                name,
                harness,
                model,
                may_set,
                take,
                body,
            }) => {
                let may_set = may_set.as_deref().map(texts);
                builder
                    .field("name", FieldValue::Text(name))
                    .field("harness", FieldValue::Text(harness))
                    .field(
                        "model",
                        model
                            .as_deref()
                            .map_or(FieldValue::Absent, FieldValue::Text),
                    )
                    .field(
                        "may_set",
                        may_set
                            .as_deref()
                            .map_or(FieldValue::Absent, FieldValue::List),
                    )
                    .field("take", FieldValue::Text(&take_text(take)))
                    .field("body", FieldValue::Bytes(body.as_bytes()))
            }
            DefinitionWrite::AgentSave {
                name,
                observation,
                patch:
                    AgentPatch {
                        harness,
                        model,
                        may_set,
                        take,
                        body,
                    },
            } => {
                let may_set = may_set.as_ref().map(|list| list.as_deref().map(texts));
                let take = take.as_deref().map(take_text);
                builder
                    .field("name", FieldValue::Text(name))
                    .field("observation", FieldValue::Text(observation))
                    .field(
                        "harness",
                        harness
                            .as_deref()
                            .map_or(FieldValue::Absent, FieldValue::Text),
                    )
                    .field(
                        "model",
                        match model {
                            None => FieldValue::Absent,
                            Some(None) => FieldValue::Null,
                            Some(Some(model)) => FieldValue::Text(model),
                        },
                    )
                    .field(
                        "may_set",
                        match &may_set {
                            None => FieldValue::Absent,
                            Some(None) => FieldValue::Null,
                            Some(Some(list)) => FieldValue::List(list),
                        },
                    )
                    .field(
                        "take",
                        take.as_deref().map_or(FieldValue::Absent, FieldValue::Text),
                    )
                    .field(
                        "body",
                        body.as_deref().map_or(FieldValue::Absent, |body| {
                            FieldValue::Bytes(body.as_bytes())
                        }),
                    )
            }
            DefinitionWrite::QueueAdd { name, owner }
            | DefinitionWrite::QueueSave { name, owner } => builder
                .field("name", FieldValue::Text(name))
                .field("owner", FieldValue::Text(owner)),
        }
    }

    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        Scope {
            branch: position.and_then(|position| position.branch().map(str::to_owned)),
            repository,
            ..Scope::default()
        }
    }

    /// The request is accepted against the primary's tip: the commit the
    /// write is made on, and where a retry looks for its own.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let repository = resolve_root(call.service, &self.root)?;
        let root = repository.root();
        check_definition_form(&self.write).map_err(|refused| Answer::stopped(refused.code))?;
        let inaccessible = |_| Answer::stopped(ResultCode::RepositoryInaccessible);
        let git = git2::Repository::open(root).map_err(inaccessible)?;
        let configuration = committed_configuration(&git);
        if configuration
            .as_ref()
            .is_some_and(|configuration| configuration.integration() == Integration::PullRequest)
        {
            return Err(Answer::stopped(ResultCode::PullRequestMode));
        }
        // The primary's tip, where the configuration names one; where it
        // does not read, what is checked out, and the domain step answers.
        let base_ref = match configuration {
            Some(configuration) => format!("refs/heads/{}", configuration.primary_branch),
            None => {
                String::from_utf8_lossy(git.head().map_err(inaccessible)?.name_bytes()).into_owned()
            }
        };
        Ok(Prepared {
            observation: None,
            family: Some(OperationFamily::Local),
            position: Position::of(root, &base_ref).map_err(inaccessible)?,
            expected: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        self.call(call.service, accepted)
    }

    /// Whatever the row says, the step is called again: it reads Git and the
    /// store for what an earlier call did.
    fn reenter(
        &mut self,
        _call: &CallContext<'_>,
        _accepted: &Accepted,
        _journal: JournalRow,
    ) -> Result<Entered, Ran> {
        Ok(Entered::Unfinished)
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        self.call(call.service, accepted)
    }
}

/// What the repository shows of an unfinished request of the four commands,
/// without the input.
pub(crate) fn recorded(journal: Option<&JournalRow>) -> (Effects, bool) {
    (Effects::not_requested(), committed_and_unfinished(journal))
}

#[cfg(test)]
#[path = "definition_tests.rs"]
mod tests;
