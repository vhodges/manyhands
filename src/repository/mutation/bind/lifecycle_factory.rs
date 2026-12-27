//! The factory's close (Cycle 06c, K-2, Part B): `ticket close` through the
//! ordinary request boundary for the dispatcher, with the operator's standing
//! consent in place of a confirmation and the tips in the request's digest.
//!
//! It wraps a `LifecycleBinding<Close>` and shares its one call path
//! (`call_with`), so that `ticket close`'s own paths are as they were, and
//! differs from it in six places:
//!
//! - **Consent.** `needs_confirmation` is false (R-5). Nothing but the
//!   dispatcher's call builds it, and no `Mutation` names it.
//! - **Digest.** `fields` adds the tips, so the same request ID sent with
//!   other tips is `request_mismatch`.
//! - **The preview checks are `prepare`'s** (ruling 2-1), since a refusal
//!   there writes nothing and leaves no request accepted: observe, the
//!   configuration and identity, a closure that holds the ticket (`held`),
//!   what blocks it, and a ticket branch that is not the tips' `context`
//!   (`external_change`). What is left, the published primary, is checked by
//!   the library close before it begins.
//! - **The domain call** is the close with expected tips.
//! - **Re-entry** calls the domain again with the request's own tips (the
//!   digest binds them), where `confirm::reenter` would compare a
//!   confirmation's preview. A request that had begun nothing checks what
//!   `prepare` checks, and its record is deleted when that refuses.
//! - **What the request stores** (ruling 2-2, U-7). An answer whose code is
//!   not on K-1's transient list finishes the request, whatever its closure
//!   operation did: `Standing::Final` finishes a record without reading the
//!   operation's row, so a close that stopped after its checkpoint leaves its
//!   operation unfinished for `operation resume`, which no accepted request
//!   holds. A transient code stays owed, and the same request continues it.
//!   Three corners, as the ruling accepts them: a call that meets a parent
//!   already complete or answered by another caller stores this call's
//!   code; `Stopped { journal: None }` (a registry that cannot be read) is
//!   left as it is, since finishing needs the same registry; the offers of the
//!   same request or its cancellation are dropped from a finished answer,
//!   since nothing sends it again. A context stop the library ended before
//!   its checkpoint answers with the stop's own code and data (ruling 2-3),
//!   not the ended record's `external_change`.

use std::path::PathBuf;

use super::{
    Accepted, Answer, Binding, CallContext, Close, Confirmed, EndedWithoutCheckpoint, Entered,
    LifecycleBinding, LifecycleBlocker, Observed, Place, Prepared, Ran, Row, Standing,
    closure_exists, primary_position,
};
use crate::{
    canonical::ItemId,
    repository::{
        ClosureTips, OperationFamily, RepositoryService,
        mutation::{
            command::Command,
            evidence::Position,
            identity::{FieldValue, IntentDigestBuilder},
        },
        promotion::run::transient_code,
        recovery::JournalRow,
    },
    results::{ResultCode, Scope},
};

/// The factory's close of one ticket against `tips`.
pub(in super::super::super) struct FactoryClose {
    inner: LifecycleBinding<Close>,
    tips: ClosureTips,
}

impl LifecycleBinding<Close> {
    /// The binding of the factory's close of `id` against `tips`.
    pub(in super::super::super) fn factory_close(
        root: PathBuf,
        id: ItemId,
        tips: ClosureTips,
    ) -> FactoryClose {
        FactoryClose {
            inner: Self::new(root, id),
            tips,
        }
    }
}

impl FactoryClose {
    /// What a request that has not begun must pass (ruling 2-1), in order.
    /// Reads only. Sets what the run is given. The repository's root.
    fn check(&mut self, service: &RepositoryService) -> Result<PathBuf, Answer> {
        let (root, repository_id, observed) = self.inner.observe(service)?;
        if let Observed::Blocked(blockers) = &observed
            && matches!(blockers.as_slice(), [LifecycleBlocker::IdentityRequired])
        {
            return Err(Answer::stopped(ResultCode::IdentityRequired)
                .with_data(self.inner.blocked_data(blockers.clone())));
        }
        if matches!(observed, Observed::PublicationRemoteRequired) {
            return Err(Answer::stopped(ResultCode::PublicationRemoteRequired));
        }
        self.inner.held(service, repository_id)?;
        let exists = closure_exists(&observed);
        let ready = match observed {
            Observed::Ready(ready) => ready,
            Observed::Blocked(blockers) => {
                return Err(self.inner.blocked_again(service, &root, blockers));
            }
            // A close's preview is ready or blocked, or offers nothing.
            Observed::Cleanup(_)
            | Observed::NothingToWithdraw
            | Observed::PrimaryHoldsDocument
            | Observed::PublicationRemoteRequired => {
                return Err(Answer::stopped(ResultCode::InternalError));
            }
        };
        if ready.context_oid != self.tips.context {
            return Err(Answer::stopped(ResultCode::ExternalChange));
        }
        self.inner.expected = Some(ready.expected);
        self.inner.closure_exists = exists;
        Ok(root)
    }
}

/// What the request stores of `ran` (ruling 2-2).
fn finishing(mut ran: Ran) -> Ran {
    if !transient_code(ran.answer.code) && matches!(ran.standing, Standing::Owed) {
        ran.standing = Standing::Final;
        ran.answer.recovery.clear();
    }
    ran
}

impl Binding for FactoryClose {
    fn command(&self) -> Command {
        self.inner.command()
    }

    fn needs_confirmation(&self) -> bool {
        false
    }

    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        self.inner.ended_without_checkpoint()
    }

    fn place(&self) -> Place<'_> {
        self.inner.place()
    }

    fn target(&self) -> String {
        self.inner.target()
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let ClosureTips {
            context,
            published_primary,
        } = self.tips;
        self.inner
            .fields(builder)
            .field("tips_context", FieldValue::Text(&context.to_string()))
            .field(
                "tips_published_primary",
                FieldValue::Text(&published_primary.to_string()),
            )
    }

    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        self.inner.scope(repository, position)
    }

    fn settled(&self, service: &RepositoryService, accepted: &Accepted) {
        self.inner.settled(service, accepted);
    }

    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let root = self.check(call.service)?;
        let position = primary_position(&root)?;
        Ok(Prepared {
            family: Some(OperationFamily::Remote),
            position,
            expected: None,
            // No confirmation, so nothing to compare.
            observation: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        finishing(self.inner.call_with(call, accepted, false, Some(self.tips)))
    }

    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        match self.inner.row(call, accepted, &journal) {
            Row::Impossible => Err(Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::NotRun { journal },
            }),
            Row::Answers(ran) => Err(*ran),
            Row::Recorded | Row::Unfinished => Ok(Entered::Unfinished),
            // Nothing of the request was begun. The tips are what the
            // library checks before it begins; the preview's refusals are
            // `prepare`'s, and answer with the record deleted.
            Row::Unrecorded => match self.check(call.service) {
                Ok(_) => Ok(Entered::Unfinished),
                Err(answer) => Err(Ran {
                    answer,
                    standing: Standing::Stopped {
                        journal: Some(JournalRow::Absent),
                    },
                }),
            },
        }
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        finishing(self.inner.call_with(call, accepted, true, Some(self.tips)))
    }
}
