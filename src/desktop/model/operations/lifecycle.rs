//! The lifecycle answers and the lifecycle lock's state `Operations` keeps
//! (D5 A2, A3).

use std::path::Path;

use manyhands::{
    canonical::ItemId,
    repository::{ItemDtoKind, MutationDataDto},
    results::Envelope,
};

use super::Operations;
use crate::desktop::{
    model::{
        lifecycle_lock::{LifecycleLocks, LockKey},
        stamp::repo_key,
    },
    services::requests::{DesktopRequestId, Intent, LifecycleVerb},
};

/// What a kept lifecycle answer is about, for the scheduler's record of what
/// it shared (design Part K, LP9).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Subject {
    /// The item, by LP1's search.
    pub item: ItemId,
    /// The item's kind, when the request, the row or the data says.
    pub kind: Option<ItemDtoKind>,
    /// The request's own verb when it is a lifecycle request, else, for a
    /// resume, that of the lifecycle row it names when the rows list it
    /// (R-25).
    pub verb: Option<LifecycleVerb>,
}

impl Operations {
    /// The last answer of the lifecycle `id`: a promotion's or a closure's,
    /// or a resume's with lifecycle data. `None` while it is queued or
    /// running again, and for any other request.
    pub(crate) fn lifecycle_answer(
        &self,
        id: DesktopRequestId,
    ) -> Option<&Envelope<MutationDataDto>> {
        self.lifecycles.get(&id)
    }

    /// Whether the answer `envelope` of the request `id` is kept as a
    /// lifecycle answer (design Part K, LP1): the answer of a lifecycle
    /// request, whatever its data; any answer whose data is a lifecycle's,
    /// `Lifecycle`, `PullRequestClosure`, `PullRequestPromotion` or
    /// `ContextCleanup`, to whatever request (a resume, a resend); and the
    /// answer of a resume of a listed lifecycle row of an item that carries
    /// data of any variant, a child's conflict or a host stop (decision 11;
    /// Ruling 6a-7). A resume answered with no data stays a resume's own
    /// message and code.
    pub(super) fn keeps_lifecycle_answer(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
    ) -> bool {
        if matches!(
            envelope.data,
            Some(
                MutationDataDto::Lifecycle(_)
                    | MutationDataDto::PullRequestClosure(_)
                    | MutationDataDto::PullRequestPromotion(_)
                    | MutationDataDto::ContextCleanup(_)
            )
        ) {
            return true;
        }
        let Some(request) = self.request(id) else {
            return false;
        };
        request.intent.lifecycle_verb().is_some()
            || (envelope.data.is_some() && self.listed_resume(&request.intent).is_some())
    }

    /// The lifecycle row of an item that `intent` resumes, as the rows last
    /// read list it: its verb, kind and item.
    fn listed_resume(&self, intent: &Intent) -> Option<(LifecycleVerb, ItemDtoKind, &str)> {
        let Intent::OperationResume { root, operation_id } = intent else {
            return None;
        };
        self.locks
            .item_of(&repo_key(root), &operation_id.to_string())
    }

    /// The verb of `intent`: its own, or for a resume the verb of the
    /// lifecycle row of its operation, as the rows last read list it (R-25;
    /// Ruling 7-2). `None` for any other request.
    pub(crate) fn verb_of(&self, intent: &Intent) -> Option<LifecycleVerb> {
        intent
            .lifecycle_verb()
            .or_else(|| self.listed_resume(intent).map(|(verb, ..)| verb))
    }

    /// The item a lifecycle answer of `intent` is about (LP1): the data's
    /// `item_id`, else the answer's `scope.item_id`, else the lock row of
    /// the operation a resume names, else the request's intent.
    fn answered_item(
        &self,
        intent: &Intent,
        envelope: &Envelope<MutationDataDto>,
    ) -> Option<String> {
        let named = match &envelope.data {
            Some(MutationDataDto::Lifecycle(data)) => Some(data.item_id.clone()),
            Some(MutationDataDto::PullRequestPromotion(data)) => Some(data.item_id.clone()),
            Some(MutationDataDto::ContextCleanup(data)) => Some(data.item_id.clone()),
            _ => None,
        };
        named
            .or_else(|| envelope.scope.item_id.clone())
            .or_else(|| {
                self.listed_resume(intent)
                    .map(|(_, _, item)| item.to_owned())
            })
            .or_else(|| intent.lifecycle_item().map(|(_, _, item)| item.to_string()))
    }

    /// What the finished request `id`'s answer `envelope` is about when it
    /// is a lifecycle's: the answer of a lifecycle request, or of a resume,
    /// that is kept as a lifecycle answer, with its item found. `None` for
    /// any other.
    pub(crate) fn lifecycle_subject(
        &self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
    ) -> Option<Subject> {
        let intent = &self.request(id)?.intent;
        if intent.lifecycle_item().is_none() && !matches!(intent, Intent::OperationResume { .. }) {
            return None;
        }
        if !self.keeps_lifecycle_answer(id, envelope) {
            return None;
        }
        let item = self.answered_item(intent, envelope)?.parse().ok()?;
        let listed = self.listed_resume(intent);
        let kind = intent
            .lifecycle_item()
            .map(|(_, kind, _)| kind)
            .or_else(|| match &envelope.data {
                Some(MutationDataDto::PullRequestClosure(_)) => Some(ItemDtoKind::Ticket),
                Some(MutationDataDto::PullRequestPromotion(_)) => Some(ItemDtoKind::Document),
                Some(MutationDataDto::Lifecycle(data)) => Some(data.kind),
                _ => listed.map(|(_, kind, _)| kind),
            });
        Some(Subject {
            item,
            kind,
            // A request's own verb first; a resume's is its listed row's.
            verb: intent
                .lifecycle_verb()
                .or_else(|| listed.map(|(verb, ..)| verb)),
        })
    }

    /// A finished request of an item's lifecycle, or a resume that
    /// answered with lifecycle data, tells the lock: until the rows are
    /// read again the item awaits, and the answer sets or ends its L-4
    /// exemption (D5 A2; R-21, R-22). Its item is found from the data's
    /// `item_id`, else the answer's `scope.item_id`, else the lock row of
    /// the operation a resume names, else the request's intent (LP1).
    pub(super) fn lifecycle_answered(
        &mut self,
        id: DesktopRequestId,
        envelope: &Envelope<MutationDataDto>,
    ) {
        let Some(request) = self.request(id) else {
            return;
        };
        let Some(root) = request.intent.root().and_then(Path::to_str) else {
            return;
        };
        let data = match &envelope.data {
            Some(MutationDataDto::Lifecycle(data)) => Some(data.as_ref()),
            _ => None,
        };
        let Some(item) = self.answered_item(&request.intent, envelope) else {
            return;
        };
        let key = LockKey::new(root, &item);
        self.locks.answered(key, id, data);
    }

    /// The lifecycle lock's state.
    pub(crate) fn locks(&self) -> &LifecycleLocks {
        &self.locks
    }

    /// Whether Clean up… may be offered for the item `id` of `kind` in `root`
    /// as far as the lifecycle rows and the retirements say (design Part K,
    /// LP6), for the item's header and for the poll's offers alike: no
    /// lifecycle row is listed for it, with or without an operation ID,
    /// locked or not; its repository's rows have been read and the last read
    /// did not fail; and no retirement of it is offered (`retire_offered`),
    /// queued or running (`worker_retiring`, which only the worker knows, and
    /// this model's marks and entries). A prepare would refuse the item
    /// otherwise (Cycle 05 CC3), or a retirement would take its copy.
    pub(crate) fn cleanup_open(
        &self,
        root: &str,
        kind: ItemDtoKind,
        id: &str,
        retire_offered: bool,
        worker_retiring: bool,
    ) -> bool {
        self.locks.rows_known(root)
            && !self.locks.lists(&LockKey::new(root, id))
            && !retire_offered
            && !worker_retiring
            && !self.is_retiring(root, kind, id)
    }

    /// The lifecycle lock's state, to change.
    pub(crate) fn locks_mut(&mut self) -> &mut LifecycleLocks {
        &mut self.locks
    }
}
