//! `conflict abandon`: a pending synchronization conflict is given up. It
//! needs confirmation. Under the repository's leases it puts the worktree back
//! at the item's last commit, only when every path the merge wrote is as the
//! merge wrote it, ends the synchronization's row and releases its request. It
//! contacts no remote and moves no reference. See
//! `docs/plans/2026-12-28-giving-up-a-pending-conflict-design.md`.

use std::path::{Path, PathBuf};

use crate::repository::mutation::confirm::{self, Row, Seen};
use crate::results::{Effects, ResultCode, Scope, WriteEffect};

use super::{
    super::{
        super::{
            OperationId, RepositoryErrorKind, RepositoryService, SynchronizationTarget,
            read::{remote_action, remote_phase},
            recovery::JournalRow,
            remote::give_up::{
                ConflictGiveUpOutcome, ConflictGiveUpPlan, ConflictGiveUpPreview,
                ConflictGiveUpRefusal, GiveUpStanding, GiveUpWorktree,
            },
        },
        command::Command,
        dto::{
            ConflictAbandonPathDto, ConflictAbandonPreviewDto, MutationDataDto,
            OperationMutationDto, PreviewDetailsDto, PreviewEffect,
        },
        evidence::Position,
        identity::{IntentDigestBuilder, ScopeKey},
        observe::{Observation, ObservationDigest},
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Previewed, Ran, Standing, refused,
};

/// The input of `conflict abandon`: the root of the repository, and the ID of
/// the conflict to give up, which is whatever `conflict show` takes.
#[derive(Clone)]
pub struct ConflictAbandonInput {
    pub root: PathBuf,
    pub operation_id: OperationId,
}

/// `conflict abandon`: see the module's account. What its preview covers is
/// the conflict as it stands: the row's phase and owner epoch, the step and
/// its conflict digest, whether the worktree is put back, and each path the
/// merge wrote. A conflict that moved on, or a worktree that changed, since
/// is `external_change`. The request holds no operation of its own.
pub(crate) struct ConflictAbandonBinding {
    root: PathBuf,
    operation_id: OperationId,
    /// How the conflict stood when this call observed it: what the domain
    /// call is told to expect.
    seen: Option<GiveUpStanding>,
}

impl From<ConflictAbandonInput> for ConflictAbandonBinding {
    fn from(input: ConflictAbandonInput) -> Self {
        let ConflictAbandonInput { root, operation_id } = input;
        Self {
            root,
            operation_id,
            seen: None,
        }
    }
}

/// The request's own journal row: it has none.
const NO_ROW: JournalRow = JournalRow::Absent;

impl ConflictAbandonBinding {
    fn scope_key(&self) -> Option<ScopeKey> {
        match self.place() {
            Place::Repository(root) => ScopeKey::for_repository(root),
            Place::NewRepository(root) => ScopeKey::for_new_repository(root),
            Place::Application => None,
        }
    }

    /// Reads how the conflict stands. Nothing is written.
    fn observe(
        &self,
        service: &RepositoryService,
    ) -> Result<(ScopeKey, ConflictGiveUpPreview), Answer> {
        let scope = self
            .scope_key()
            .ok_or_else(|| Answer::stopped(ResultCode::InvalidPath))?;
        let repository = service
            .resolve_repository(Path::new(scope.as_str()))
            .map_err(|error| Answer::of_read(&error))?;
        let found = service
            .preview_conflict_give_up(&repository, self.operation_id)
            .map_err(|error| {
                let blocker = error.blocker().cloned();
                refused(error).naming(service, Path::new(scope.as_str()), blocker.as_ref())
            })?;
        Ok((scope, found))
    }

    /// The digest of what was observed: what a confirmation stores, and what
    /// a later observation is compared with.
    fn digest(plan: &ConflictGiveUpPlan) -> ObservationDigest {
        let command = Command::ConflictAbandon.name();
        let standing = &plan.standing;
        let observation = Observation::of(command)
            .text("operation", &plan.operation_id.to_string())
            .text("row_phase", remote_phase(standing.row_phase).0)
            .text("owner_epoch", &standing.owner_epoch.to_string())
            .text("window", &standing.window_number.to_string())
            .text("ordinal", &standing.ordinal.to_string())
            .text("step", standing.step_phase)
            .text(
                "worktree",
                match standing.worktree {
                    GiveUpWorktree::Restore => "restore",
                    GiveUpWorktree::AlreadyClean => "already_clean",
                },
            );
        let observation = match standing.conflict_digest {
            Some(digest) => observation.text("conflict", &blake3::Hash::from(digest).to_hex()),
            None => observation.absent("conflict"),
        };
        let observation = plan.paths.iter().fold(observation, |observation, path| {
            observation.text(
                if path.conflicted {
                    "conflicted_path"
                } else {
                    "merged_path"
                },
                &path.display_path,
            )
        });
        ObservationDigest::of_state(command, observation.finish())
    }

    /// The answer to a refusal: its code, and the paths it names.
    fn refusal(&self, refusal: &ConflictGiveUpRefusal) -> Answer {
        let paths = match refusal {
            ConflictGiveUpRefusal::WorktreeChanged(paths) => paths.clone(),
            _ => Vec::new(),
        };
        let reason = match refusal {
            ConflictGiveUpRefusal::NotAConflict => "not_a_conflict",
            ConflictGiveUpRefusal::WorktreeChanged(_) => "worktree_changed",
            ConflictGiveUpRefusal::ResolutionInProgress => "resolution_in_progress",
            ConflictGiveUpRefusal::Unproven => "worktree_unproven",
        };
        let answer = Answer::stopped(refusal.code());
        if *refusal == ConflictGiveUpRefusal::NotAConflict {
            return answer;
        }
        answer.with_data(MutationDataDto::Operation(OperationMutationDto {
            operation_id: self.operation_id.to_string(),
            action: None,
            state: reason.to_owned(),
            step: None,
            item_id: None,
            worktree: None,
            paths,
            paths_complete: true,
            committed: false,
            released_request_id: None,
        }))
    }

    fn data(&self, plan: &ConflictGiveUpPlan, root: &Path) -> MutationDataDto {
        let (action, item_id) = match &plan.target {
            SynchronizationTarget::Primary => (
                crate::repository::RemoteOperationAction::SynchronizePrimary,
                None,
            ),
            SynchronizationTarget::Context { item_id, .. } => (
                crate::repository::RemoteOperationAction::SynchronizeContext,
                Some(item_id.to_string()),
            ),
        };
        MutationDataDto::Operation(OperationMutationDto {
            operation_id: plan.operation_id.to_string(),
            action: Some(remote_action(action)),
            state: remote_phase(crate::repository::RemoteOperationPhase::Cancelled)
                .0
                .to_owned(),
            step: Some("conflict_given_up".to_owned()),
            item_id,
            worktree: relative_worktree(root, &plan.worktree),
            paths: plan
                .paths
                .iter()
                .map(|path| path.display_path.clone())
                .collect(),
            paths_complete: true,
            committed: false,
            released_request_id: plan.owner.clone(),
        })
    }

    /// The domain call, and what it came to: one guarded sequence, which
    /// happened or did not.
    fn call(&self, service: &RepositoryService, accepted: &Accepted) -> Ran {
        let root = accepted.root();
        let Some(seen) = self.seen.clone() else {
            return Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::Stopped { journal: None },
            };
        };
        let repository = match service.resolve_repository(&root) {
            Ok(repository) => repository,
            Err(error) => {
                return Ran {
                    answer: Answer::of_read(&error),
                    standing: Standing::Stopped { journal: None },
                };
            }
        };
        match service.give_up_conflict(
            &repository,
            self.operation_id,
            Some(&seen),
            &accepted.request_id.to_string(),
        ) {
            Ok(ConflictGiveUpOutcome::GivenUp(plan)) => Ran {
                answer: Answer {
                    // The worktree was put back, or was clean already.
                    effects: Effects {
                        write: if plan.standing.worktree == GiveUpWorktree::Restore {
                            WriteEffect::Written
                        } else {
                            WriteEffect::Unchanged
                        },
                        ..Effects::not_requested()
                    },
                    ..Answer::stopped(ResultCode::Ok).with_data(self.data(&plan, &root))
                },
                standing: Standing::Final,
            },
            // What is there is not what was shown, or no longer a conflict.
            Ok(ConflictGiveUpOutcome::Changed) => Ran {
                answer: Answer::stopped(ResultCode::ExternalChange),
                standing: Standing::Stopped {
                    journal: Some(NO_ROW),
                },
            },
            Ok(ConflictGiveUpOutcome::Refused(refusal)) => Ran {
                answer: self.refusal(&refusal),
                standing: Standing::Stopped {
                    journal: Some(NO_ROW),
                },
            },
            // A process came back to work under the row: nothing was
            // changed, and the request is answered `busy`, naming it. Any
            // other failure may leave the end unknown, and the record is
            // kept for the same request to find out.
            Err(error) => {
                let busy = error.kind == RepositoryErrorKind::RepositoryBusy;
                let blocker = error.blocker().cloned();
                Ran {
                    answer: refused(error).naming(service, &root, blocker.as_ref()),
                    standing: Standing::Stopped {
                        journal: busy.then_some(NO_ROW),
                    },
                }
            }
        }
    }
}

/// The worktree relative to the root with forward slashes, `.` for the root.
fn relative_worktree(root: &Path, worktree: &Path) -> Option<String> {
    let relative = crate::repository::path_identity::relative_to_stored(worktree, root).ok()??;
    if relative.as_os_str().is_empty() {
        Some(".".to_owned())
    } else {
        crate::results::relative_path_string(&relative)
    }
}

impl Binding for ConflictAbandonBinding {
    fn command(&self) -> Command {
        Command::ConflictAbandon
    }

    /// The request has no operation, so no row of its own is ever read.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::SaysNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    /// The conflict to give up, by the ID the request names.
    fn target(&self) -> String {
        self.operation_id.to_string()
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with: the scope and the target.
            root: _,
            operation_id: _,
            // What a call observed, and no part of the request.
            seen: _,
        } = self;
        builder
    }

    fn scope(&self, repository: Option<String>, _position: Option<&Position>) -> Scope {
        Scope {
            repository,
            ..Scope::default()
        }
    }

    /// Observes. The boundary compares the digest with the confirmation's and
    /// refuses a request whose preview is stale as `external_change`. A
    /// conflict a live process holds is `busy`, naming it; one that is
    /// refused answers its refusal.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let (_, found) = self.observe(call.service)?;
        let plan = match found {
            ConflictGiveUpPreview::Ready(plan) => plan,
            ConflictGiveUpPreview::Refused(refusal) => return Err(self.refusal(&refusal)),
        };
        let observation = Self::digest(&plan).to_stored();
        self.seen = Some(plan.standing);
        Ok(Prepared {
            // One guarded sequence, with no operation ID and no row.
            family: None,
            position: Position {
                base_ref: None,
                base_oid: None,
            },
            expected: None,
            observation: Some(observation),
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        self.call(call.service, accepted)
    }

    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        confirm::reenter(self, call, accepted, journal)
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        Some(self)
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        self.call(call.service, accepted)
    }
}

impl Confirmed for ConflictAbandonBinding {
    /// No row is read for a request with no operation.
    fn row(&mut self, _call: &CallContext<'_>, _accepted: &Accepted, journal: &JournalRow) -> Row {
        if *journal == NO_ROW {
            Row::Unrecorded
        } else {
            Row::Impossible
        }
    }

    fn observe_again(
        &mut self,
        call: &CallContext<'_>,
        _accepted: &Accepted,
        _journal: &JournalRow,
    ) -> Result<Seen, Ran> {
        let found = match self.observe(call.service) {
            Ok((_, found)) => found,
            // Nothing is known of the conflict: the record is kept.
            Err(answer) => {
                return Err(Ran {
                    answer,
                    standing: Standing::Stopped { journal: None },
                });
            }
        };
        match found {
            ConflictGiveUpPreview::Ready(plan) => {
                self.seen = Some(plan.standing.clone());
                Ok(Seen::State {
                    found: Self::digest(&plan),
                    own: None,
                })
            }
            // No longer a conflict: it was given up, by this request's own
            // work or another's. The end state holds.
            ConflictGiveUpPreview::Refused(ConflictGiveUpRefusal::NotAConflict) => {
                Ok(Seen::EndState(Answer::stopped(ResultCode::AlreadyApplied)))
            }
            ConflictGiveUpPreview::Refused(refusal) => Err(Ran {
                answer: self.refusal(&refusal),
                standing: Standing::NotRun { journal: NO_ROW },
            }),
        }
    }

    /// A preview is given of a conflict that can be given up. One that is
    /// not a conflict is `invalid_input`, and one that is refused answers its
    /// refusal. The preview names the paths the merge wrote, and what stays.
    fn preview(&mut self, call: &CallContext<'_>) -> Result<Previewed, Answer> {
        let (scope, found) = self.observe(call.service)?;
        let plan = match found {
            ConflictGiveUpPreview::Ready(plan) => plan,
            ConflictGiveUpPreview::Refused(refusal) => return Err(self.refusal(&refusal)),
        };
        let restores = plan.standing.worktree == GiveUpWorktree::Restore;
        let mut effects = Vec::new();
        if restores {
            effects.push(PreviewEffect::WorktreeRestored);
        }
        effects.push(PreviewEffect::ConflictClosed);
        if plan.parent.is_some() {
            effects.push(PreviewEffect::ParentWaiting);
        }
        if plan.owner.is_some() {
            effects.push(PreviewEffect::RequestReleased);
        }
        let root = Path::new(scope.as_str());
        Ok(Previewed {
            observation: Self::digest(&plan).to_stored(),
            effects,
            details: PreviewDetailsDto::ConflictAbandon(ConflictAbandonPreviewDto {
                root: scope.as_str().to_owned(),
                operation_id: plan.operation_id.to_string(),
                comment_operation_id: plan.comment_operation_id.map(|id| id.to_string()),
                parent_operation_id: plan.parent.map(|parent| parent.to_string()),
                item_id: match &plan.target {
                    SynchronizationTarget::Primary => None,
                    SynchronizationTarget::Context { item_id, .. } => Some(item_id.to_string()),
                },
                stage: plan.stage.to_owned(),
                worktree: relative_worktree(root, &plan.worktree).unwrap_or_else(|| ".".into()),
                paths: plan
                    .paths
                    .iter()
                    .map(|path| ConflictAbandonPathDto {
                        path: path.display_path.clone(),
                        conflicted: path.conflicted,
                    })
                    .collect(),
                worktree_restored: restores,
                request_id: plan.owner.clone(),
                files_changed: restores,
                git_state_changed: restores,
            }),
        })
    }
}
