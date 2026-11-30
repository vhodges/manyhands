//! The sheet's entry points (D5 design, B5; decision 16): what opening it
//! takes, from an operation area entry whose answer stopped on a conflict
//! (a share, a post, a local synchronization or a lifecycle, L1's
//! `ResolveChildConflict`) or from a pending row whose conflict waits to be
//! resolved, after a restart too. The item tab's banner and the lifecycle
//! dialog know their item, and build their `Opening` themselves.
//!
//! An entry names the item by its short code, or its short ID, and never
//! its title (Privacy); the sheet reads the item's work folder when the
//! entry does not know it.

use std::path::PathBuf;

use gpui_kit::FocusHandle;
use manyhands::{
    canonical::ItemId,
    repository::{AuthoringKind, ItemDtoKind, OperationId},
};

use super::{Opening, SheetSource};
use crate::desktop::{
    model::operations::{Operations, ReviewOf},
    services::{
        pending_conflicts::{PendingConflict, PendingSource},
        requests::{DesktopRequest, DesktopRequestId, Intent, LifecycleVerb},
    },
    view::{
        lifecycle::{Heading, short_id},
        operations::scope_name,
    },
};

/// What an entry opens the sheet on.
pub(crate) struct Entry {
    source: SheetSource,
    root: PathBuf,
    operation_id: OperationId,
    item: ItemId,
    kind: ItemDtoKind,
    slug: Option<String>,
    folder: Option<PathBuf>,
}

fn kind_of(kind: AuthoringKind) -> ItemDtoKind {
    match kind {
        AuthoringKind::Document => ItemDtoKind::Document,
        AuthoringKind::Ticket => ItemDtoKind::Ticket,
    }
}

/// The sheet's source of a child's conflict of the lifecycle `verb`, which
/// `held` is when this session holds its request: a pull-request
/// repository's promote merges nothing, so it is told from a direct one
/// (K90c).
pub(crate) fn lifecycle_source(
    verb: LifecycleVerb,
    pull_request: bool,
    held: Option<DesktopRequestId>,
) -> SheetSource {
    match verb {
        // A cleanup has no child, so none of its answers is a conflict (K81):
        // this arm is never reached for it.
        LifecycleVerb::Close | LifecycleVerb::Cleanup => SheetSource::Close(held),
        LifecycleVerb::Withdraw => SheetSource::Withdraw(held),
        LifecycleVerb::Promote if pull_request => SheetSource::Approve(held),
        LifecycleVerb::Promote => SheetSource::Merge(held),
    }
}

impl Entry {
    /// The conflict the finished request `request` last stopped on, when
    /// it did: a share's, a post's, a local synchronization's, or a
    /// lifecycle's child, as the close's or merge's this session holds. A
    /// resume's names its item when the answer does: a local
    /// synchronization's, or a lifecycle's child as the lifecycle row's
    /// (R-10). A resumed remote synchronization's names none here; its
    /// pending row does (`of_pending`).
    pub(crate) fn of_request(
        request: &DesktopRequest,
        operations: &Operations,
        pull_request: bool,
    ) -> Option<Self> {
        let review = operations.review(request.id)?;
        if let Some((verb, kind, item)) = request.intent.lifecycle_item() {
            let source = lifecycle_source(verb, pull_request, Some(request.id));
            return Some(Self {
                source,
                root: request.intent.root()?.to_path_buf(),
                operation_id: review.operation_id,
                item: item.clone(),
                kind,
                slug: None,
                folder: None,
            });
        }
        let (source, root, kind, item) = match &request.intent {
            Intent::ItemSync { root, kind, id } => (SheetSource::Share, root, kind_of(*kind), id),
            Intent::CommentAdd { root, kind, id, .. } => {
                (SheetSource::Post, root, kind_of(*kind), id)
            }
            Intent::LocalContextSync { root, kind, id, .. } => {
                (SheetSource::Local, root, kind_of(*kind), id)
            }
            Intent::OperationResume { root, .. } => {
                let (item, kind) = review.item.as_ref()?;
                // The row's own verb, as the rows last read list it, tells a
                // withdraw from a close (final review M-2); the kind only
                // when the row is not listed.
                let listed = operations
                    .locks()
                    .verb_of(root.to_str()?, &review.operation_id.to_string());
                let source = match (review.of, kind) {
                    (ReviewOf::Local, _) => SheetSource::Local,
                    (ReviewOf::Lifecycle, ItemDtoKind::Ticket) => {
                        let verb = listed.unwrap_or(LifecycleVerb::Close);
                        lifecycle_source(verb, pull_request, None)
                    }
                    (ReviewOf::Lifecycle, ItemDtoKind::Document) => {
                        let verb = listed.unwrap_or(LifecycleVerb::Promote);
                        lifecycle_source(verb, pull_request, None)
                    }
                    (ReviewOf::Synchronization, _) => return None,
                };
                (source, root, *kind, item)
            }
            _ => return None,
        };
        Some(Self {
            source,
            root: root.clone(),
            operation_id: review.operation_id,
            item: item.clone(),
            kind,
            slug: None,
            folder: None,
        })
    }

    /// A pending row of `root` whose conflict waits to be resolved. A
    /// lifecycle's parent is read as its child's, whose resolution resumes
    /// the row (R-10). `listed` is the row's verb as the rows last read list
    /// it (`LifecycleLocks::verb_of`), which tells a withdraw's row from a
    /// close's; a row not listed is read by its source.
    pub(crate) fn of_pending(
        root: PathBuf,
        conflict: &PendingConflict,
        pull_request: bool,
        listed: Option<LifecycleVerb>,
    ) -> Self {
        let source = match conflict.source {
            PendingSource::Local => SheetSource::Local,
            PendingSource::Synchronization => SheetSource::Share,
            PendingSource::Close => {
                lifecycle_source(listed.unwrap_or(LifecycleVerb::Close), pull_request, None)
            }
            PendingSource::Promote => {
                lifecycle_source(listed.unwrap_or(LifecycleVerb::Promote), pull_request, None)
            }
        };
        Self {
            source,
            root,
            operation_id: conflict.operation_id,
            item: conflict.item.clone(),
            kind: conflict.kind,
            slug: conflict.slug.clone(),
            folder: conflict.folder.clone(),
        }
    }

    /// Where the conflict stopped.
    #[cfg(test)]
    pub(crate) fn source(&self) -> SheetSource {
        self.source
    }

    /// The repository the conflict is in.
    pub(crate) fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// What opening the sheet on the entry takes, in the repository whose
    /// main branch and publication remote the workspace knows as `known`;
    /// focus goes back to `origin`. `Workspace::show_resolve` opens it
    /// (Wave 04 Cycle 05b B2).
    pub(crate) fn opening(
        self,
        (primary, remote): (Option<String>, Option<Option<String>>),
        origin: FocusHandle,
    ) -> Opening {
        let heading = Heading {
            kind: self.kind,
            short: self
                .slug
                .unwrap_or_else(|| short_id(&self.item.to_string())),
            title: None,
            repository: scope_name(Some(&self.root)),
            primary,
            remote,
        };
        Opening {
            source: self.source,
            root: self.root,
            operation_id: self.operation_id,
            item: self.item,
            heading,
            folder: self.folder,
            origin,
        }
    }
}
