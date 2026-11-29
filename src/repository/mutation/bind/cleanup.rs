//! `context cleanup`: one verb over two lifecycles. Its input names the item
//! and no kind, so the binding finds the kind (CC1) and then is the
//! lifecycle binding of that kind's cleanup, which does the rest as a close's
//! does: its preview, its consent, its run and its replay.
//!
//! The kind is read from an unfinished record of the item (which a request
//! that goes on is of), else from the index's item, else from the context's
//! local branch. None of the three is an item that is not there:
//! `item_not_found`, with nothing recorded.

use std::{path::PathBuf, sync::OnceLock};

use crate::{
    canonical::ItemId,
    results::{ResultCode, Scope},
};

use super::{
    super::{
        super::{
            AuthoringKind, ItemDtoKind, RepositoryOperation, RepositoryService,
            authoring_kind_segment, closure,
            promotion::{self, record::PromotionRecord},
            recovery::JournalRow,
        },
        command::Command,
        confirm::{Row, Seen},
        evidence::Position,
        identity::IntentDigestBuilder,
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Previewed, Ran, Standing,
    lifecycle::{CleanupDocument, CleanupTicket, LifecycleBinding},
    resolve_root,
};

/// The input of `context cleanup`: the item, whose kind is its own.
#[derive(Clone, Debug)]
pub struct ContextCleanupInput {
    pub root: PathBuf,
    pub id: ItemId,
}

/// The lifecycle binding of the item's kind, once it is known.
enum Kind {
    Ticket(LifecycleBinding<CleanupTicket>),
    Document(LifecycleBinding<CleanupDocument>),
}

/// Runs `$call` on whichever binding `$kind` holds.
macro_rules! of_kind {
    ($kind:expr, $binding:ident => $call:expr) => {
        match $kind {
            Kind::Ticket($binding) => $call,
            Kind::Document($binding) => $call,
        }
    };
}

pub(crate) struct ContextCleanupBinding {
    root: PathBuf,
    id: ItemId,
    kind: OnceLock<Kind>,
}

impl From<ContextCleanupInput> for ContextCleanupBinding {
    fn from(input: ContextCleanupInput) -> Self {
        let ContextCleanupInput { root, id } = input;
        Self {
            root,
            id,
            kind: OnceLock::new(),
        }
    }
}

impl ContextCleanupBinding {
    /// The item's kind: its unfinished record's (a request that goes on is of
    /// that record's table), else the index's, else the kind of the context
    /// branch the repository holds for it.
    fn kind_of(&self, service: &RepositoryService) -> Result<AuthoringKind, Answer> {
        let repository = resolve_root(service, &self.root)?;
        let repository_id = repository.registration_id();
        let held = service
            .read_session(RepositoryOperation::Read, |db| {
                if promotion::unfinished_operation::<closure::record::ClosureRecord>(
                    db,
                    repository_id,
                    &self.id,
                )?
                .is_some()
                {
                    return Ok(Some(AuthoringKind::Ticket));
                }
                if promotion::unfinished_operation::<PromotionRecord>(db, repository_id, &self.id)?
                    .is_some()
                {
                    return Ok(Some(AuthoringKind::Document));
                }
                Ok(None)
            })
            .map_err(|error| Answer::of_read(&error))?;
        if let Some(kind) = held {
            return Ok(kind);
        }
        if let Ok(item) = service.show_item(&repository, &self.id) {
            return Ok(match item.kind {
                ItemDtoKind::Ticket => AuthoringKind::Ticket,
                ItemDtoKind::Document => AuthoringKind::Document,
            });
        }
        if let Ok(git) = git2::Repository::open(repository.root()) {
            for kind in [AuthoringKind::Ticket, AuthoringKind::Document] {
                let branch = format!(
                    "refs/heads/manyhands/{}/{}",
                    authoring_kind_segment(&kind),
                    self.id
                );
                if git.refname_to_id(&branch).is_ok() {
                    return Ok(kind);
                }
            }
        }
        Err(Answer::stopped(ResultCode::ItemNotFound))
    }

    /// The binding of the item's kind, found once.
    fn bound(&self, service: &RepositoryService) -> Result<&Kind, Answer> {
        if let Some(kind) = self.kind.get() {
            return Ok(kind);
        }
        let kind = match self.kind_of(service)? {
            AuthoringKind::Ticket => {
                Kind::Ticket(LifecycleBinding::new(self.root.clone(), self.id.clone()))
            }
            AuthoringKind::Document => {
                Kind::Document(LifecycleBinding::new(self.root.clone(), self.id.clone()))
            }
        };
        Ok(self.kind.get_or_init(|| kind))
    }

    fn bound_mut(&mut self, service: &RepositoryService) -> Result<&mut Kind, Answer> {
        self.bound(service)?;
        Ok(self.kind.get_mut().expect("the kind was found"))
    }

    /// An answer given for a request whose item's kind cannot be found: it ran
    /// nothing, and leaves no record.
    fn unfound(answer: Answer) -> Ran {
        Ran {
            answer,
            standing: Standing::Stopped {
                journal: Some(JournalRow::Absent),
            },
        }
    }
}

impl Binding for ContextCleanupBinding {
    fn command(&self) -> Command {
        Command::ContextCleanup
    }

    /// A parent usually has no journal row, and records phases and no
    /// checkpoint step.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::SaysNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    /// The bare ID, whatever the item's kind: what the request is of does not
    /// depend on how the kind was found.
    fn target(&self) -> String {
        self.id.to_string()
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with: the scope and the target.
            root: _,
            id: _,
            // What a call found, and no part of the request.
            kind: _,
        } = self;
        builder
    }

    /// A cleanup is placed on primary, as a direct close is: it reaches no
    /// pull-request branch.
    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        Scope {
            repository,
            item_id: Some(self.id.to_string()),
            branch: position.and_then(|position| position.branch().map(str::to_owned)),
            worktree: None,
            remote: None,
        }
    }

    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        of_kind!(self.bound_mut(call.service)?, binding => binding.prepare(call))
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        match self.bound(call.service) {
            Ok(kind) => of_kind!(kind, binding => binding.run(call, accepted)),
            Err(answer) => Self::unfound(answer),
        }
    }

    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        match self.bound_mut(call.service) {
            Ok(kind) => of_kind!(kind, binding => binding.reenter(call, accepted, journal)),
            Err(answer) => Err(Self::unfound(answer)),
        }
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        Some(self)
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, entered: &Entered) -> Ran {
        match self.bound(call.service) {
            Ok(kind) => of_kind!(kind, binding => binding.rerun(call, accepted, entered)),
            Err(answer) => Self::unfound(answer),
        }
    }
}

impl Confirmed for ContextCleanupBinding {
    fn preview(&mut self, call: &CallContext<'_>) -> Result<Previewed, Answer> {
        of_kind!(self.bound_mut(call.service)?, binding => binding.preview(call))
    }

    fn row(&mut self, call: &CallContext<'_>, accepted: &Accepted, journal: &JournalRow) -> Row {
        match self.bound_mut(call.service) {
            Ok(kind) => of_kind!(kind, binding => binding.row(call, accepted, journal)),
            Err(answer) => Row::answers(Self::unfound(answer)),
        }
    }

    fn observe_again(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: &JournalRow,
    ) -> Result<Seen, Ran> {
        match self.bound_mut(call.service) {
            Ok(kind) => of_kind!(kind, binding => binding.observe_again(call, accepted, journal)),
            Err(answer) => Err(Self::unfound(answer)),
        }
    }
}
