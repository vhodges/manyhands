//! The lifecycle answers and the lifecycle lock's state `Operations` keeps
//! (D5 A2, A3).

use std::path::Path;

use manyhands::{
    repository::{ItemDtoKind, MutationDataDto},
    results::Envelope,
};

use super::Operations;
use crate::desktop::{
    model::lifecycle_lock::{LifecycleLocks, LockKey},
    services::requests::{DesktopRequestId, Intent},
};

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
    /// read list it: its kind and item.
    fn listed_resume(&self, intent: &Intent) -> Option<(ItemDtoKind, &str)> {
        let Intent::OperationResume { root, operation_id } = intent else {
            return None;
        };
        self.locks
            .item_of(root.to_str()?, &operation_id.to_string())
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
        let named = match &envelope.data {
            Some(MutationDataDto::Lifecycle(data)) => Some(data.item_id.clone()),
            Some(MutationDataDto::PullRequestPromotion(data)) => Some(data.item_id.clone()),
            Some(MutationDataDto::ContextCleanup(data)) => Some(data.item_id.clone()),
            _ => None,
        };
        let Some(item) = named
            .or_else(|| envelope.scope.item_id.clone())
            .or_else(|| {
                self.listed_resume(&request.intent)
                    .map(|(_, item)| item.to_owned())
            })
            .or_else(|| {
                request
                    .intent
                    .lifecycle_item()
                    .map(|(_, _, item)| item.to_string())
            })
        else {
            return;
        };
        let key = LockKey::new(root, &item);
        self.locks.answered(key, id, data);
    }

    /// The lifecycle lock's state.
    pub(crate) fn locks(&self) -> &LifecycleLocks {
        &self.locks
    }

    /// The lifecycle lock's state, to change.
    pub(crate) fn locks_mut(&mut self) -> &mut LifecycleLocks {
        &mut self.locks
    }
}
