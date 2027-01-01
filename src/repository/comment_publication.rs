//! Local-first comment publication. Git owns content; this module owns correlation.
use super::*;
use keys::{SessionCredentialProvider, SessionCredentials};
use transport::HostApproval;

#[derive(Clone)]
pub struct PublishCommentRequest {
    pub comment: SubmitCommentRequest,
    pub approval: Option<HostApproval>,
    pub confirmed_identity: Option<ConfirmedCommitIdentity>,
}
impl From<SubmitCommentRequest> for PublishCommentRequest {
    fn from(comment: SubmitCommentRequest) -> Self {
        Self {
            comment,
            approval: None,
            confirmed_identity: None,
        }
    }
}
impl fmt::Debug for PublishCommentRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PublishCommentRequest(<redacted>)")
    }
}

#[derive(Clone)]
pub struct RetryCommentPublicationRequest {
    pub root: PathBuf,
    pub operation_id: OperationId,
    pub approval: Option<HostApproval>,
    pub confirmed_identity: Option<ConfirmedCommitIdentity>,
    pub restart: bool,
}
impl fmt::Debug for RetryCommentPublicationRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RetryCommentPublicationRequest")
            .field("operation_id", &self.operation_id)
            .field("restart", &self.restart)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct CommentReceipt {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub item_id: canonical::ItemId,
    pub comment_id: canonical::ItemId,
    pub parent_id: Option<canonical::ItemId>,
    pub operation_id: OperationId,
    pub synchronization_id: OperationId,
    pub comment_path: PathBuf,
    pub context_branch: String,
    pub checkpoint_oid: git2::Oid,
}
impl fmt::Debug for CommentReceipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommentReceipt")
            .field("operation_id", &self.operation_id)
            .field("synchronization_id", &self.synchronization_id)
            .field("comment_id", &self.comment_id)
            .field("checkpoint_oid", &self.checkpoint_oid)
            .finish_non_exhaustive()
    }
}

pub enum CommentPublicationPendingReason {
    NoPublicationRemote,
    LocalRecoveryRequired,
    Synchronization(Box<SynchronizationError>),
}
impl fmt::Debug for CommentPublicationPendingReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPublicationRemote => f.write_str("NoPublicationRemote"),
            Self::LocalRecoveryRequired => f.write_str("LocalRecoveryRequired"),
            Self::Synchronization(error) => f
                .debug_tuple("Synchronization")
                .field(&error.to_string())
                .finish(),
        }
    }
}
#[derive(Debug)]
pub enum CommentPublicationState {
    Published {
        oid: git2::Oid,
    },
    AlreadyCurrent {
        oid: git2::Oid,
    },
    Pending {
        reason: CommentPublicationPendingReason,
    },
    /// The registration's publication is off: the comment is saved and
    /// nothing is pending, since nothing was asked of the remote.
    NotRequested,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommentIndexingState {
    pub local_pending: bool,
    pub remote_pending: bool,
}
pub enum CommentSubmissionOutcome {
    IdentityRequired {
        context: ItemContext,
    },
    Saved {
        receipt: Box<CommentReceipt>,
        publication: CommentPublicationState,
        indexing: CommentIndexingState,
        /// Local context and this call's checkpoint effect, not publication authority.
        context: ItemContext,
        checkpoint: LocalCheckpoint,
    },
}

/// Preserves the pre-checkpoint category while redacting backend diagnostics.
pub struct CommentSubmissionError {
    pub kind: RepositoryErrorKind,
    pub operation_id: Option<OperationId>,
    error: Box<RepositoryError>,
    /// The refusal came after the comment's binding was inserted, and
    /// released it with its row's rejection, having written nothing.
    released: bool,
}
impl CommentSubmissionError {
    /// Whether the refusal released the binding it inserted, having
    /// written nothing: the same operation then binds afresh (R-34).
    pub(crate) fn released(&self) -> bool {
        self.released
    }
    pub fn external_change(&self) -> Option<&ExternalChangeDiagnostic> {
        self.error.external_change()
    }
    /// The operation whose row the submission was refused for, when
    /// another's row is why; see `RepositoryError::blocker`.
    pub fn blocker(&self) -> Option<&crate::repository::Blocker> {
        self.error.blocker()
    }

    /// The lock that held the submission back, when no operation is
    /// named for it; see `RepositoryError::busy_reason`.
    pub fn busy_reason(&self) -> Option<crate::repository::BusyReason> {
        self.error.busy_reason()
    }
}
impl From<RepositoryError> for CommentSubmissionError {
    fn from(error: RepositoryError) -> Self {
        Self {
            kind: error.kind,
            operation_id: None,
            error: Box::new(error),
            released: false,
        }
    }
}
impl fmt::Debug for CommentSubmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommentSubmissionError")
            .field("kind", &self.kind)
            .field("operation_id", &self.operation_id)
            .finish()
    }
}
impl fmt::Display for CommentSubmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "comment submission requires recovery ({:?})", self.kind)
    }
}
impl std::error::Error for CommentSubmissionError {}

/// The author a comment's front matter names when `comment add` is given
/// one (decision 9, R-7): `Name <email>`, at most 256 bytes. The name and
/// the email are each nonempty, hold no control character, neither begin
/// nor end with white space, and are ones a commit signature carries
/// unchanged; the email holds an `@`, and neither holds an angle bracket
/// (fact 57). It is written verbatim, in place of the text the Git
/// identity would give.
#[derive(Clone)]
pub(crate) struct CommentAuthor(String);

/// A `created_by` that is not an author `comment add` writes. It holds
/// nothing of the value it was given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommentAuthorError;

impl CommentAuthor {
    /// The most bytes an author is written with.
    const LIMIT: usize = 256;

    /// `text` as an author, or why it is not one; see the type.
    pub(crate) fn parse(text: &str) -> Result<Self, CommentAuthorError> {
        if text.len() > Self::LIMIT {
            return Err(CommentAuthorError);
        }
        let (name, email) = text
            .strip_suffix('>')
            .and_then(|rest| rest.split_once(" <"))
            .ok_or(CommentAuthorError)?;
        for value in [name, email] {
            if value.is_empty()
                || value.contains(['<', '>'])
                || value.chars().any(char::is_control)
                || value.trim() != value
            {
                return Err(CommentAuthorError);
            }
        }
        if !email.contains('@') {
            return Err(CommentAuthorError);
        }
        match git2::Signature::now(name, email) {
            Ok(signature) if signature.name() == Some(name) && signature.email() == Some(email) => {
            }
            Ok(_) | Err(_) => return Err(CommentAuthorError),
        }
        Ok(Self(text.to_owned()))
    }

    /// The author, as it is written.
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

pub(super) fn recovery_error() -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::SubmitComment,
        None,
        RepositoryErrorKind::RecoveryRequired,
        "original comment checkpoint requires reconciliation",
    )
}

/// What publishes a comment's checkpoint: given the request of the
/// binding's child synchronization, it makes the domain call and returns
/// what it came to, or `None` when it made no call. The public functions
/// pass one over `synchronize_remote`, with the default settings and no
/// observer. `comment add` passes one over its session, with the merging
/// settings and an observer that reports progress and stops at safe
/// points (R-3).
pub(crate) type Synchronizer<'a> = dyn FnMut(SynchronizeRemoteRequest) -> Option<Result<SynchronizationResult, SynchronizationError>>
    + 'a;

#[cfg(test)]
thread_local! {
    /// How many times `prove_comment_receipt` has proved a receipt on this
    /// thread.
    static RECEIPT_PROOFS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many receipts this thread has proved so far.
#[cfg(test)]
pub(super) fn receipt_proofs_for_testing() -> usize {
    RECEIPT_PROOFS.with(std::cell::Cell::get)
}

/// A comment's publication left pending by `error`, its synchronization's.
/// A repository error is told as the submission's, of the same kind and
/// with nothing of its text, and keeps the operation in its way, which the
/// comment's answer names.
pub(super) fn pending_synchronization(error: SynchronizationError) -> CommentPublicationState {
    let error = match error {
        SynchronizationError::Repository(error) => SynchronizationError::Repository(
            RepositoryError::new(
                RepositoryOperation::SubmitComment,
                None,
                error.kind,
                "context synchronization requires recovery",
            )
            .with_blocker(error.blocker().cloned()),
        ),
        error => error,
    };
    CommentPublicationState::Pending {
        reason: CommentPublicationPendingReason::Synchronization(Box::new(error)),
    }
}

impl RepositoryService {
    pub fn submit_comment<P: SessionCredentialProvider>(
        &self,
        request: PublishCommentRequest,
        session: &mut SessionCredentials<P>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        self.submit_comment_with(request, None, false, false, &mut |request| {
            Some(self.synchronize_remote(request, session))
        })
    }

    /// `submit_comment` as `comment add` calls it (R-3, R-4).
    ///
    /// - `author`, when given, is written as the comment's `created_by` in
    ///   place of the Git identity's text (R-7). A commit identity is
    ///   needed all the same.
    /// - `restart` is passed to every request `synchronize` is given. A
    ///   request that enters again sets it (fact 65): a proved receipt is
    ///   published without writing again, and a stopped child is taken up.
    /// - `release_unwritten` selects the binding's semantics; see
    ///   `checkpoint_comment_locally_with`.
    /// - `synchronize` makes the publication's one domain call.
    pub(crate) fn submit_comment_with(
        &self,
        request: PublishCommentRequest,
        author: Option<CommentAuthor>,
        restart: bool,
        release_unwritten: bool,
        synchronize: &mut Synchronizer<'_>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        self.submit_comment_with_metadata(
            request,
            &MetadataPatch::default(),
            author,
            restart,
            release_unwritten,
            synchronize,
        )
    }

    /// `submit_comment_with` that also writes `metadata`, the project-defined
    /// front-matter keys of the new comment.
    pub(crate) fn submit_comment_with_metadata(
        &self,
        request: PublishCommentRequest,
        metadata: &MetadataPatch,
        author: Option<CommentAuthor>,
        restart: bool,
        release_unwritten: bool,
        synchronize: &mut Synchronizer<'_>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        self.publish_comment_with_config(
            request,
            metadata,
            None,
            author,
            restart,
            release_unwritten,
            synchronize,
        )
    }

    /// Whether the request already has its checkpoint, so it is past the
    /// point where the remote's closure is checked. A binding alone does
    /// not show one: an interruption between the file write and the commit
    /// leaves a binding that a retry still checkpoints. A binding that
    /// cannot be read, or whose checkpoint is recorded, is the submission's
    /// own to answer.
    pub(crate) fn comment_has_checkpoint(&self, root: &Path, id: OperationId) -> bool {
        match self.read_comment_binding(root, id) {
            Ok(None) => false,
            Ok(Some(binding)) => {
                binding.checkpoint_oid.is_some()
                    || self.prove_comment_receipt(root, &binding, None).is_ok()
            }
            Err(_) => true,
        }
    }

    #[doc(hidden)]
    pub fn submit_comment_with_identity_config_for_testing<P: SessionCredentialProvider>(
        &self,
        request: PublishCommentRequest,
        effective_config: &Config,
        session: &mut SessionCredentials<P>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        self.publish_comment_with_config(
            request,
            &MetadataPatch::default(),
            Some(effective_config),
            None,
            false,
            false,
            &mut |request| Some(self.synchronize_remote(request, session)),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn publish_comment_with_config(
        &self,
        request: PublishCommentRequest,
        metadata: &MetadataPatch,
        config: Option<&Config>,
        author: Option<CommentAuthor>,
        restart: bool,
        release_unwritten: bool,
        synchronize: &mut Synchronizer<'_>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        let id = request.comment.target.operation_id;
        // Set by a refusal that released the binding it inserted.
        let mut released = false;
        let result = (|| {
            let (_, root) = canonical_repository_root(
                &request.comment.target.root,
                RepositoryOperation::SubmitComment,
            )?;
            let intended = intended_unknown(metadata);
            if let Some(binding) = self.read_comment_binding(&root, id)? {
                binding.matches_request(&request.comment)?;
                if let Ok((receipt, time)) = self.prove_comment_receipt(
                    &root,
                    &binding,
                    Some((&request.comment.body, &intended)),
                ) {
                    let persistence_pending = self
                        .store_comment_receipt(&root, &binding, receipt.checkpoint_oid, &time)
                        .is_err();
                    return self.continue_comment_publication(
                        receipt,
                        LocalCheckpoint::NoChange,
                        request.approval,
                        request.confirmed_identity,
                        restart,
                        persistence_pending,
                        synchronize,
                    );
                }
                // Recorded receipts are immutable; failed proof cannot authorize a
                // return to the file-writing half of submission.
                if binding.checkpoint_oid.is_some() {
                    return Err(recovery_error());
                }
            }
            // The public path goes on through the function it always
            // called (fact 73); only the binding asks for its semantics,
            // or gives an author.
            let local = if release_unwritten || author.is_some() || !metadata.is_empty() {
                self.checkpoint_comment_locally_with(
                    request.comment.clone(),
                    metadata,
                    config,
                    author,
                    release_unwritten,
                    &mut released,
                )?
            } else {
                self.checkpoint_comment_locally(request.comment.clone(), config)?
            };
            let (context, checkpoint, pending, mut binding) = match local {
                LocalCommentCheckpointOutcome::IdentityRequired { context } => {
                    return Ok(CommentSubmissionOutcome::IdentityRequired { context });
                }
                LocalCommentCheckpointOutcome::Saved {
                    context,
                    checkpoint,
                    binding,
                } => (context, checkpoint, false, binding),
                LocalCommentCheckpointOutcome::IndexPending {
                    context,
                    checkpoint,
                    binding,
                } => (context, checkpoint, true, binding),
            };
            // The local checkpoint proves its receipt from Git and records
            // it. One recorded with this commit is not proved again.
            let mut recorded = None;
            if let LocalCheckpoint::Checkpointed { commit_oid }
            | LocalCheckpoint::RefreshPending { commit_oid } = &checkpoint
            {
                if binding.receipt_recorded && binding.checkpoint_oid == Some(*commit_oid) {
                    recorded = binding.created_at.clone();
                }
                binding.checkpoint_oid = Some(*commit_oid);
            }
            let proved = match (recorded, binding.checkpoint_oid) {
                (Some(time), Some(oid)) => Ok((binding_receipt(&root, &binding, oid), time)),
                _ => self.prove_comment_receipt(
                    &root,
                    &binding,
                    Some((&request.comment.body, &intended)),
                ),
            };
            let (receipt, time) = match proved {
                Ok(value) => value,
                Err(error) => {
                    // A scoped commit returned by the local writer remains
                    // authoritative even if later correlation proof is refused.
                    // Never turn it into an unsaved result or attempt transport.
                    if let LocalCheckpoint::Checkpointed { commit_oid }
                    | LocalCheckpoint::RefreshPending { commit_oid } = &checkpoint
                    {
                        return Ok(CommentSubmissionOutcome::Saved {
                            receipt: Box::new(binding_receipt(&root, &binding, *commit_oid)),
                            context,
                            checkpoint,
                            publication: CommentPublicationState::Pending {
                                reason: CommentPublicationPendingReason::LocalRecoveryRequired,
                            },
                            indexing: CommentIndexingState {
                                local_pending: true,
                                remote_pending: false,
                            },
                        });
                    }
                    return Err(error);
                }
            };
            let persisted = self
                .store_comment_receipt(&root, &binding, receipt.checkpoint_oid, &time)
                .is_ok();
            // The local OID is already proved even if receipt/cache writes now fail.
            if !persisted || pending {
                return Ok(CommentSubmissionOutcome::Saved {
                    receipt: Box::new(receipt),
                    context,
                    checkpoint,
                    publication: CommentPublicationState::Pending {
                        reason: CommentPublicationPendingReason::LocalRecoveryRequired,
                    },
                    indexing: CommentIndexingState {
                        local_pending: true,
                        remote_pending: false,
                    },
                });
            }
            if self
                .check_failure(
                    FailurePoint::CommentAfterLocalHandoff,
                    RepositoryOperation::SubmitComment,
                    &root,
                )
                .is_err()
            {
                return Ok(CommentSubmissionOutcome::Saved {
                    receipt: Box::new(receipt),
                    context,
                    checkpoint,
                    publication: pending_synchronization(SynchronizationError::Interrupted),
                    indexing: CommentIndexingState::default(),
                });
            }
            self.continue_comment_publication(
                receipt,
                checkpoint,
                request.approval,
                request.confirmed_identity,
                restart,
                false,
                synchronize,
            )
        })();
        result.map_err(|error: RepositoryError| {
            let mut error = CommentSubmissionError::from(error);
            error.operation_id = Some(id);
            error.released = released;
            error
        })
    }

    pub fn retry_comment_publication<P: SessionCredentialProvider>(
        &self,
        request: RetryCommentPublicationRequest,
        session: &mut SessionCredentials<P>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        self.retry_comment_publication_with(request, &mut |request| {
            Some(self.synchronize_remote(request, session))
        })
    }

    /// `retry_comment_publication`, publishing through `synchronize`
    /// (R-3). It never writes a comment.
    pub(crate) fn retry_comment_publication_with(
        &self,
        request: RetryCommentPublicationRequest,
        synchronize: &mut Synchronizer<'_>,
    ) -> Result<CommentSubmissionOutcome, CommentSubmissionError> {
        let result = (|| {
            let (_, root) =
                canonical_repository_root(&request.root, RepositoryOperation::SubmitComment)?;
            let binding = self
                .read_comment_binding(&root, request.operation_id)?
                .ok_or_else(recovery_error)?;
            // Reconciliation may recover a commit-before-receipt interruption, but
            // never writes a comment or guesses a creation time.
            let (receipt, time) = self.prove_comment_receipt(&root, &binding, None)?;
            let persistence_pending = self
                .store_comment_receipt(&root, &binding, receipt.checkpoint_oid, &time)
                .is_err();
            self.continue_comment_publication(
                receipt,
                LocalCheckpoint::NoChange,
                request.approval,
                request.confirmed_identity,
                request.restart,
                persistence_pending,
                synchronize,
            )
        })();
        result.map_err(|error: RepositoryError| {
            let mut error = CommentSubmissionError::from(error);
            error.operation_id = Some(request.operation_id);
            error
        })
    }

    /// This lookup grants no ownership: the existing child cancellation API decides.
    pub fn cancel_comment_publication(
        &self,
        root: &Path,
        operation_id: OperationId,
    ) -> Result<bool, CommentSubmissionError> {
        let (_, root) = canonical_repository_root(root, RepositoryOperation::SubmitComment)?;
        let binding = self
            .read_comment_binding(&root, operation_id)?
            .ok_or_else(recovery_error)?;
        let active = self
            .active_remote_operation(&root)?
            .is_some_and(|child| child.operation_id() == binding.synchronization_id);
        if active {
            self.cancel_remote_operation(&root, binding.synchronization_id)?;
        }
        Ok(active)
    }

    #[allow(clippy::too_many_arguments)]
    fn continue_comment_publication(
        &self,
        receipt: CommentReceipt,
        checkpoint: LocalCheckpoint,
        approval: Option<HostApproval>,
        confirmed_identity: Option<ConfirmedCommitIdentity>,
        restart: bool,
        persistence_pending: bool,
        synchronize: &mut Synchronizer<'_>,
    ) -> Result<CommentSubmissionOutcome, RepositoryError> {
        let context = receipt.context();
        let mut indexing = CommentIndexingState::default();
        let pending = self
            .comment_local_pending(&receipt.root, receipt.operation_id)
            .unwrap_or(true);
        if pending && !persistence_pending {
            let _ = self.repair_comment_handoff(&receipt);
        }
        indexing.local_pending = persistence_pending
            || self
                .comment_local_pending(&receipt.root, receipt.operation_id)
                .unwrap_or(true);
        let mut publication = CommentPublicationState::Pending {
            reason: CommentPublicationPendingReason::LocalRecoveryRequired,
        };
        if !indexing.local_pending {
            publication = self.synchronize_comment_receipt(
                &receipt,
                approval,
                confirmed_identity,
                restart,
                synchronize,
                &mut indexing,
            );
        }
        Ok(CommentSubmissionOutcome::Saved {
            receipt: Box::new(receipt),
            publication,
            indexing,
            context,
            checkpoint,
        })
    }

    fn repair_comment_handoff(&self, receipt: &CommentReceipt) -> Result<(), RepositoryError> {
        let (repository, root) =
            canonical_repository_root(&receipt.root, RepositoryOperation::SubmitComment)?;
        // Git proof has already established the authoritative checkpoint. Only
        // its unfinished pre-index observation may advance; a live index owner
        // retains its state and epoch for the existing refresh claim protocol.
        {
            let _lease = repository_lease(&repository, &root, RepositoryOperation::SubmitComment)?;
            if let Err(error) = registered_repository_id(
                &self.registry_path,
                &root,
                RepositoryOperation::SubmitComment,
            ) {
                if error.kind == RepositoryErrorKind::RepositoryNotRegistered {
                    self.park_comment_registration_handoff(&root, receipt.operation_id)?;
                }
                return Err(error);
            }
            let _guard = cache_write_guard(
                &self.registry_path,
                &root,
                RepositoryOperation::SubmitComment,
            )?;
            let connection = open_registry(&self.registry_path, &mut |_| {})?;
            // Its time is now by the wall clock the index's times are read
            // by, after the commit Git has proved: a row whose commit is
            // observed is read by its time (design decision 32).
            connection.execute("UPDATE operation_records SET state='authoring_checkpoint_observed',completed_step='authoring_checkpoint_observed',observed_at=max(observed_at,?3)
                WHERE operation_ulid=?1 AND root_path=?2 AND action='submit_comment' AND (state IN ('created','worktree_observed','comment_checkpoint_intent','authoring_destination_observed') OR (state='completed' AND completed_step='comment_registration_pending'))",
                params![receipt.operation_id.to_string(),root.to_str(),OffsetDateTime::now_utc().unix_timestamp()]).map_err(|_| recovery_error())?;
        }
        // The row's own hand-off: the comment's context, which the row
        // records it owes, and nothing else (one an older build began, which
        // records none, still gets a refresh of the whole repository).
        self.resume_hand_off(RefreshRepositoryRequest {
            root,
            operation_id: receipt.operation_id,
        })?;
        Ok(())
    }

    pub(super) fn synchronize_comment_receipt(
        &self,
        receipt: &CommentReceipt,
        approval: Option<HostApproval>,
        confirmed_identity: Option<ConfirmedCommitIdentity>,
        restart: bool,
        synchronize: &mut Synchronizer<'_>,
        indexing: &mut CommentIndexingState,
    ) -> CommentPublicationState {
        let pending = pending_synchronization;
        let child = self.comment_child_authority(&receipt.root, receipt.synchronization_id);
        let child = match child {
            Ok(child) => child,
            Err(_) => return pending(SynchronizationError::RecoveryRequired),
        };
        // Publication is off for the registration: nothing is asked of the
        // remote, and nothing is pending. This is answered before the
        // containment check and before the configuration is read, so a
        // comment whose context has moved, or whose configuration names a
        // remote the clone lacks, is not requested all the same (design
        // Part C; PG10). A child that has a remote row is its own authority.
        // A setting that cannot be read is not read as on: the comment stays
        // saved and pending, and nothing is asked of the remote.
        if child.is_none() {
            match self.registration_publication(&receipt.root) {
                Ok(Some(Publication::Off)) => return CommentPublicationState::NotRequested,
                Ok(Some(Publication::On) | None) => {}
                Err(_) => return pending(SynchronizationError::RecoveryRequired),
            }
        }
        let terminal = child == Some(true);
        // This check permits unrelated dirty work but refuses a moved context or
        // missing/replaced canonical blob, including local-only pending replay.
        if !terminal {
            match receipt.contained_at_context() {
                Ok(true) => {}
                Ok(false) => return pending(SynchronizationError::RecoveryRequired),
                // A worktree beyond the traversal's bound is the bound's own
                // error, not a context that needs recovery.
                Err(error) => return pending(SynchronizationError::Repository(error)),
            }
        }
        if child.is_none() {
            match read_configuration_for(&receipt.root, RepositoryOperation::SubmitComment) {
                Ok(ConfigurationInspection::Valid(config))
                    if config.publication_remote.is_none() =>
                {
                    return CommentPublicationState::Pending {
                        reason: CommentPublicationPendingReason::NoPublicationRemote,
                    };
                }
                Ok(ConfigurationInspection::Valid(_)) => {}
                _ => return pending(SynchronizationError::RecoveryRequired),
            }
        }
        // Historical authority is independent of today's branch/endpoint. A
        // nonterminal child, however, may not publish a tree missing this comment.
        let result = synchronize(SynchronizeRemoteRequest {
            root: receipt.root.clone(),
            operation_id: receipt.synchronization_id,
            target: SynchronizationTarget::Context {
                kind: receipt.kind,
                item_id: receipt.item_id.clone(),
            },
            approval,
            confirmed_identity,
            restart,
        });
        // `None`: no domain call was made, as by a session that holds no
        // credentials. Nothing was published, and the publication is left
        // pending.
        let Some(result) = result else {
            return pending(SynchronizationError::RecoveryRequired);
        };
        let outcome = match result {
            Ok(SynchronizationResult::Complete(outcome)) => outcome,
            Ok(SynchronizationResult::IndexPending(value)) => {
                indexing.remote_pending = true;
                value.authoritative
            }
            Err(error) => return pending(error),
        };
        match outcome {
            SynchronizationOutcome::Published { oid, .. } if receipt.contained_at(oid) => {
                CommentPublicationState::Published { oid }
            }
            SynchronizationOutcome::AlreadyCurrent { oid, .. } if receipt.contained_at(oid) => {
                CommentPublicationState::AlreadyCurrent { oid }
            }
            _ => pending(SynchronizationError::RecoveryRequired),
        }
    }

    pub(super) fn prove_comment_receipt(
        &self,
        root: &Path,
        binding: &recovery::CommentBinding,
        request: Option<(&str, &serde_yaml::Mapping)>,
    ) -> Result<(CommentReceipt, String), RepositoryError> {
        #[cfg(test)]
        RECEIPT_PROOFS.with(|proofs| proofs.set(proofs.get() + 1));
        let repository = Repository::open(root).map_err(|_| recovery_error())?;
        let branch = format!(
            "manyhands/{}/{}",
            authoring_kind_segment(&binding.kind),
            binding.item_id
        );
        let path = PathBuf::from(format!(
            ".manyhands/comments/{}/{}.md",
            binding.item_id, binding.comment_id
        ));
        let oid = if let Some(oid) = binding.checkpoint_oid {
            oid
        } else {
            let head = repository
                .refname_to_id(&format!("refs/heads/{branch}"))
                .map_err(|_| recovery_error())?;
            let candidate =
                find_comment_checkpoint(&repository, binding, &path)?.ok_or_else(recovery_error)?;
            if head != candidate
                && !repository
                    .graph_descendant_of(head, candidate)
                    .map_err(|_| recovery_error())?
            {
                return Err(recovery_error());
            }
            candidate
        };
        let comment = checkpoint_comment(&repository, oid, binding, &path)?;
        if let Some((body, unknown)) = request {
            if body != comment.body {
                return Err(RepositoryError::new(
                    RepositoryOperation::SubmitComment,
                    None,
                    RepositoryErrorKind::OccupiedItemPath,
                    "submitted body differs from the original checkpoint",
                ));
            }
            // Extra keys are compared as the body is: a checkpoint that
            // holds others than the request's patch is not this request's.
            if *unknown != comment.unknown {
                return Err(RepositoryError::new(
                    RepositoryOperation::SubmitComment,
                    None,
                    RepositoryErrorKind::OccupiedItemPath,
                    "submitted metadata differs from the original checkpoint",
                ));
            }
        }
        let time = comment.created_at.unix_timestamp_nanos().to_string();
        if binding
            .created_at
            .as_ref()
            .is_some_and(|recorded| recorded != &time)
        {
            return Err(recovery_error());
        }
        Ok((binding_receipt(root, binding, oid), time))
    }

    pub(super) fn comment_checkpoint_candidate_exists(
        &self,
        root: &Path,
        binding: &recovery::CommentBinding,
    ) -> Result<bool, RepositoryError> {
        let repository = Repository::open(root).map_err(|_| recovery_error())?;
        let path = PathBuf::from(format!(
            ".manyhands/comments/{}/{}.md",
            binding.item_id, binding.comment_id
        ));
        Ok(find_comment_checkpoint(&repository, binding, &path)?.is_some())
    }

    /// Refuses a parent that is not a conforming comment of the item, or
    /// that is the comment itself, before a binding row is inserted, so a
    /// refused parent leaves none (fact 19). It reads what the parent check
    /// after the context's preparation reads: the item's editing worktree
    /// when there is one, and otherwise the primary checkout, as the
    /// preparation itself reads it for the item. Content it cannot read is
    /// left to the steps that follow, which report it as they always have.
    pub(super) fn refuse_unknown_comment_parent(
        &self,
        repository: &Repository,
        root: &Path,
        request: &SubmitCommentRequest,
    ) -> Result<(), RepositoryError> {
        let Some(parent_id) = &request.parent_id else {
            return Ok(());
        };
        let operation = RepositoryOperation::SubmitComment;
        let refused = || {
            authoring_error(
                operation,
                root,
                RepositoryErrorKind::MissingAuthoringTarget,
                "the requested parent is not a conforming comment for the selected item",
            )
        };
        if parent_id == &request.comment_id {
            return Err(refused());
        }
        let context = item_context(root, request.target.kind, request.target.item_id.clone());
        let content = if context.worktree.exists() {
            if validate_context_worktree(repository, &context, true, operation).is_err() {
                return Ok(());
            }
            canonical_context_at(&context.worktree, operation)
        } else {
            canonical_context_at(root, operation)
        };
        let Ok(content) = content else {
            return Ok(());
        };
        if content.items.iter().any(|item| {
            matches!(item, canonical::CanonicalItem::Comment(comment)
                if &comment.id == parent_id && comment.item_id == context.item_id)
        }) {
            Ok(())
        } else {
            Err(refused())
        }
    }
}

/// The keys a new comment holds besides its own: the patch applied to an
/// empty mapping.
pub(super) fn intended_unknown(metadata: &MetadataPatch) -> serde_yaml::Mapping {
    let mut unknown = serde_yaml::Mapping::new();
    metadata.apply(&mut unknown);
    unknown
}

/// A receiptless retry is rare and must also notice an unreachable original
/// checkpoint. Reachable-history-only search would authorize a replacement
/// after an external reset. No object is written and no body digest is retained.
fn find_comment_checkpoint(
    repository: &Repository,
    binding: &recovery::CommentBinding,
    path: &Path,
) -> Result<Option<git2::Oid>, RepositoryError> {
    let odb = repository.odb().map_err(|_| recovery_error())?;
    let mut found = None;
    let mut ambiguous = false;
    let subject = format!("Checkpoint comment {}", binding.comment_id);
    odb.foreach(|oid| {
        if let Ok(commit) = repository.find_commit(*oid)
            && commit.parent_count() == 1
            && commit.parent_id(0).ok() == Some(binding.pre_checkpoint_oid)
            && commit.message() == Some(subject.as_str())
            && (checkpoint_comment(repository, *oid, binding, path).is_err()
                || found.replace(*oid).is_some())
        {
            ambiguous = true;
            return false;
        }
        true
    })
    .map_err(|_| recovery_error())?;
    if ambiguous {
        return Err(recovery_error());
    }
    Ok(found)
}

fn binding_receipt(
    root: &Path,
    binding: &recovery::CommentBinding,
    oid: git2::Oid,
) -> CommentReceipt {
    CommentReceipt {
        root: root.to_owned(),
        kind: binding.kind,
        item_id: binding.item_id.clone(),
        comment_id: binding.comment_id.clone(),
        parent_id: binding.parent_id.clone(),
        operation_id: binding.operation_id,
        synchronization_id: binding.synchronization_id,
        comment_path: PathBuf::from(format!(
            ".manyhands/comments/{}/{}.md",
            binding.item_id, binding.comment_id
        )),
        context_branch: format!(
            "manyhands/{}/{}",
            authoring_kind_segment(&binding.kind),
            binding.item_id
        ),
        checkpoint_oid: oid,
    }
}

pub(super) fn checkpoint_comment(
    repository: &Repository,
    oid: git2::Oid,
    binding: &recovery::CommentBinding,
    path: &Path,
) -> Result<canonical::Comment, RepositoryError> {
    let commit = repository.find_commit(oid).map_err(|_| recovery_error())?;
    if commit.parent_count() != 1
        || commit.parent_id(0).ok() != Some(binding.pre_checkpoint_oid)
        || commit.message() != Some(format!("Checkpoint comment {}", binding.comment_id).as_str())
    {
        return Err(recovery_error());
    }
    let tree = commit.tree().map_err(|_| recovery_error())?;
    let parent = commit
        .parent(0)
        .and_then(|parent| parent.tree())
        .map_err(|_| recovery_error())?;
    let diff = repository
        .diff_tree_to_tree(Some(&parent), Some(&tree), None)
        .map_err(|_| recovery_error())?;
    if diff.deltas().len() != 1 {
        return Err(recovery_error());
    }
    let delta = diff.deltas().next().ok_or_else(recovery_error)?;
    if delta.status() != git2::Delta::Added || delta.new_file().path() != Some(path) {
        return Err(recovery_error());
    }
    let entry = tree.get_path(path).map_err(|_| recovery_error())?;
    if entry.filemode() != 0o100644 {
        return Err(recovery_error());
    }
    let blob = repository
        .find_blob(entry.id())
        .map_err(|_| recovery_error())?;
    let source = std::str::from_utf8(blob.content()).map_err(|_| recovery_error())?;
    match canonical::parse_item(path, source).map_err(|_| recovery_error())? {
        canonical::CanonicalItem::Comment(comment)
            if comment.id == binding.comment_id
                && comment.item_id == binding.item_id
                && comment.parent_id == binding.parent_id =>
        {
            Ok(comment)
        }
        _ => Err(recovery_error()),
    }
}

impl CommentReceipt {
    fn context(&self) -> ItemContext {
        ItemContext {
            root: self.root.clone(),
            kind: self.kind,
            item_id: self.item_id.clone(),
            branch: self.context_branch.clone(),
            worktree: self
                .root
                .join(".manyhands/worktrees")
                .join(self.item_id.to_string()),
        }
    }
    /// Whether the context is where the comment was saved. An error is only
    /// of a worktree beyond the canonical source traversal's bound, told of
    /// the repository's root.
    fn contained_at_context(&self) -> Result<bool, RepositoryError> {
        let context = self.context();
        let Ok(repository) = Repository::open(&self.root) else {
            return Ok(false);
        };
        if let Err(error) = validate_context_worktree(
            &repository,
            &context,
            false,
            RepositoryOperation::SubmitComment,
        ) {
            return match traversal_limit_error_at(error, &self.root) {
                Some(error) => Err(error),
                None => Ok(false),
            };
        }
        let Ok(linked) = Repository::open(&context.worktree) else {
            return Ok(false);
        };
        // Both are reported: a common directory that cannot be resolved is
        // not this repository's.
        if !path_identity::same(repository.commondir(), linked.commondir()).unwrap_or(false) {
            return Ok(false);
        }
        Ok(repository
            .refname_to_id(&format!("refs/heads/{}", self.context_branch))
            .is_ok_and(|oid| self.contained_at(oid)))
    }
    fn contained_at(&self, oid: git2::Oid) -> bool {
        let check = || -> Result<bool, git2::Error> {
            let repository = Repository::open(&self.root)?;
            if oid != self.checkpoint_oid
                && !repository.graph_descendant_of(oid, self.checkpoint_oid)?
            {
                return Ok(false);
            }
            let original = repository
                .find_commit(self.checkpoint_oid)?
                .tree()?
                .get_path(&self.comment_path)?;
            let current = repository
                .find_commit(oid)?
                .tree()?
                .get_path(&self.comment_path)?;
            Ok(original.id() == current.id() && original.filemode() == current.filemode())
        };
        check().unwrap_or(false)
    }
}
