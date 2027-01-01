use crate::render::{Human, field, quoted};
use manyhands::{
    repository::*,
    results::{Effects, Envelope, Outcome, ResultCode},
};

pub const REPUBLISH: &str = "item republish";
/// The no-op preview of `item republish`: the branch is there, was never
/// published, or its deletion is not yet observed (design, Republish).
const UNPUBLISHED_NOTE: &str = "no deletion of this item's published branch is recorded, so there is nothing to republish; run item sync first (add --request-id unless you run it at a terminal), which looks at the remote, then run the republish again.";

/// What the no-op preview of an `item republish` adds to C2's line: the
/// `item sync` to run first, as a `next:` line when the repository and the
/// item are known, and the note that says why. The library offers no
/// recovery action that names a sync, and none may be added (decision 8).
/// Another command's no-op preview adds nothing.
pub fn republish_noop(envelope: &Envelope<PrepareDataDto>) -> Option<Human> {
    if envelope.command != REPUBLISH {
        return None;
    }
    let next = match (
        envelope.scope.repository.as_deref(),
        envelope.scope.item_id.as_deref(),
    ) {
        (Some(root), Some(item)) => format!(
            "next: manyhands-cli item sync --repo {} --id {}\n",
            quoted(root),
            field(item)
        ),
        _ => String::new(),
    };
    Some(Human {
        stdout: next,
        notes: vec![UNPUBLISHED_NOTE.into()],
    })
}

/// `fields`, less the top-level keys a caller shows in its own form.
pub(crate) fn fields_without(dto: &impl serde::Serialize, keys: &[&str]) -> String {
    let Ok(mut value) = serde_json::to_value(dto) else {
        return String::new();
    };
    if let Some(fields) = value.as_object_mut() {
        for key in keys {
            fields.remove(*key);
        }
    }
    fields(&value)
}

// Only published, content-free DTOs reach this formatter. Inputs never do.
// Nested field names retain their context, and every dynamic scalar is escaped.
pub(crate) fn fields(dto: &impl serde::Serialize) -> String {
    fn walk(prefix: &str, value: &serde_json::Value, out: &mut String) {
        match value {
            serde_json::Value::Object(values) => {
                for (key, value) in values {
                    let key = key.replace('_', " ");
                    let label = if prefix.is_empty() {
                        let mut c = key.chars();
                        c.next()
                            .map(|ch| ch.to_uppercase().collect::<String>() + c.as_str())
                            .unwrap_or_default()
                    } else {
                        format!("{prefix} {key}")
                    };
                    walk(&label, value, out);
                }
            }
            serde_json::Value::Array(values) => {
                if values.is_empty() {
                    out.push_str(&format!("{}: none\n", field(prefix)));
                }
                for value in values {
                    walk(prefix, value, out);
                }
            }
            value => {
                let text = match value {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Null => "none".into(),
                    _ => value.to_string(),
                };
                out.push_str(&format!("{}: {}\n", field(prefix), field(&text)));
            }
        }
    }
    let mut out = String::new();
    // Public DTOs contain only serializable scalars, arrays and objects.
    if let Ok(mut value) = serde_json::to_value(dto) {
        // Keep human field order stable even when dependencies enable preserve_order.
        value.sort_all_objects();
        walk("", &value, &mut out);
    }
    out
}
/// A repository preview's fields. The setting is shown only when the request
/// sets it, and the identity only when one is involved: JSON holds each as
/// null otherwise, and human output leaves it out.
fn repository_fields(d: &RepositoryPreviewDto) -> String {
    let absent: Vec<&str> = [
        ("publication", d.publication.is_none()),
        ("identity", d.identity.is_none()),
    ]
    .into_iter()
    .filter_map(|(key, none)| none.then_some(key))
    .collect();
    fields_without(d, &absent)
}

pub fn preview(preview: &PreviewDto) -> String {
    let details = match &preview.details {
        PreviewDetailsDto::SetupCancel(d) => fields(d),
        PreviewDetailsDto::Setup(d) => fields(d),
        PreviewDetailsDto::Repository(d) => repository_fields(d),
        PreviewDetailsDto::RemoteRemoval(d) => fields(d),
        PreviewDetailsDto::RepositoryRemoval(d) => fields(d),
        PreviewDetailsDto::KeyDeletion(d) => fields(d),
        PreviewDetailsDto::OperationAbandon(d) => {
            // What a local operation has no part in is left out.
            let absent: Vec<&str> = [
                ("retirement", d.retirement.is_none()),
                ("evidence", d.evidence.is_none()),
            ]
            .into_iter()
            .filter_map(|(key, none)| none.then_some(key))
            .collect();
            fields_without(d, &absent)
        }
        PreviewDetailsDto::ConflictAbandon(d) => conflict_abandon_details(d),
        PreviewDetailsDto::Identity(d) => fields(d),
        PreviewDetailsDto::Host(d) => fields(d),
        PreviewDetailsDto::Repair(d) => fields(d),
        PreviewDetailsDto::Republish(d) => fields(d),
        PreviewDetailsDto::ResolveHistory(d) => fields(d),
        PreviewDetailsDto::ResolveCacheLoss(d) => fields(d),
        PreviewDetailsDto::Lifecycle(d) => lifecycle_details(d),
        PreviewDetailsDto::PullRequestClosure(d) => pull_request_closure_details(d),
        PreviewDetailsDto::PullRequestPromotion(d) => pull_request_promotion_details(d),
        PreviewDetailsDto::ContextCleanup(d) => context_cleanup_details(d),
    };
    let mut out = format!("Preview of {}\n{details}", field(&preview.command));
    for effect in &preview.effects {
        out.push_str(&format!("Will {}.\n", effect_phrase(effect.effect)));
    }
    out.push_str(&format!(
        "Confirmation: {} (expires {})\n",
        field(&preview.confirmation_id),
        field(&preview.expires_at)
    ));
    out
}
/// A conflict give-up's details: its fields, less the paths, then each path
/// the merge wrote on a line of its own, through the output's field escaping.
fn conflict_abandon_details(details: &ConflictAbandonPreviewDto) -> String {
    let mut out = fields_without(details, &["paths"]);
    for path in &details.paths {
        out.push_str(&format!(
            "{}: {}\n",
            if path.conflicted {
                "Conflicted"
            } else {
                "Merged"
            },
            field(&path.path)
        ));
    }
    out
}

/// A preview's details: its fields, with each change on one line, its kind
/// beside its path, where `Changes` sorts.
fn lifecycle_details(details: &manyhands::repository::LifecyclePreviewDto) -> String {
    let fields = fields_without(details, &["changes"]);
    let changes: String = if details.changes.is_empty() {
        "Changes: none\n".into()
    } else {
        details
            .changes
            .iter()
            .map(|change| {
                format!(
                    "Changes: {} {}\n",
                    change.change.as_str(),
                    field(&change.path)
                )
            })
            .collect()
    };
    let at = fields
        .lines()
        .position(|line| {
            line.split(':')
                .next()
                .is_some_and(|label| label > "Changes")
        })
        .map_or(fields.len(), |line| {
            fields.lines().take(line).map(|text| text.len() + 1).sum()
        });
    format!("{}{changes}{}", &fields[..at], &fields[at..])
}

/// A pull-request closure's details: its fields, and for a new branch each
/// path the old context holds that the primary does not, on a line of its
/// own, through the output's field escaping.
fn pull_request_closure_details(
    details: &manyhands::repository::PullRequestClosurePreviewDto,
) -> String {
    let mut out = fields_without(details, &["unheld"]);
    for entry in &details.unheld {
        out.push_str(&format!(
            "not on {}: {} {}\n",
            field(&details.primary_branch),
            entry.change.as_str(),
            field(&entry.path)
        ));
    }
    out
}

/// A cleanup's details: its fields, and each path the context holds that the
/// primary does not on a line of its own, through the output's field escaping.
fn context_cleanup_details(details: &manyhands::repository::ContextCleanupPreviewDto) -> String {
    let mut out = fields_without(details, &["unheld"]);
    for entry in &details.unheld {
        out.push_str(&format!(
            "not on {}: {} {}\n",
            field(&details.primary_branch),
            entry.change.as_str(),
            field(&entry.path)
        ));
    }
    out
}

/// A pull-request promote's details: its fields, less its tag, then the link
/// in the words of `PullRequestLink::human_line`, on a line of its own.
fn pull_request_promotion_details(
    details: &manyhands::repository::PullRequestPromotionPreviewDto,
) -> String {
    format!(
        "{}{}\n",
        fields_without(details, &["type", "pull_request"]),
        field(&link_line(&details.pull_request))
    )
}

/// The sentence that says where to open a pull request, from the link
/// object a result carries: the forge is not part of it.
pub(crate) fn link_line(link: &manyhands::repository::PullRequestDto) -> String {
    manyhands::forge::PullRequestLink {
        source: link.source.clone(),
        target: link.target.clone(),
        forge: None,
        url: link.url.clone(),
    }
    .human_line()
}

pub fn effect_phrase(effect: PreviewEffect) -> &'static str {
    match effect {
        PreviewEffect::DirectoryCreated => "create the directory",
        PreviewEffect::RepositoryInitialized => "initialize the Git repository",
        PreviewEffect::IdentityWritten => "write the repository identity",
        PreviewEffect::HeadMoved => "move HEAD to the primary branch",
        PreviewEffect::WorktreeExclusionWritten => "exclude the managed worktrees",
        PreviewEffect::ConfigurationWritten => "write the Manyhands configuration",
        PreviewEffect::InitializationCommitted => "commit the initialization",
        PreviewEffect::RepositoryRegistered => "register the repository",
        PreviewEffect::RemoteRemoved => "remove the remote",
        PreviewEffect::RemoteTrackingRefsRemoved => "remove remote tracking references",
        PreviewEffect::BranchUpstreamsRemoved => "remove branch upstreams",
        PreviewEffect::RegistrationRemoved => "remove the repository registration",
        PreviewEffect::IndexDropped => "drop the repository index",
        PreviewEffect::OperationRecordsDropped => "drop operation records",
        PreviewEffect::RemoteStateDropped => "drop remote state",
        PreviewEffect::PrivateKeyFileDeleted => "delete the private key file",
        PreviewEffect::PublicKeyFileDeleted => "delete the public key file",
        PreviewEffect::KeyUnregistered => "unregister the key",
        PreviewEffect::OperationClosed => "close the operation",
        PreviewEffect::WorktreeRestored => "put the worktree back at the item's last commit",
        PreviewEffect::ConflictClosed => "give up the conflict",
        PreviewEffect::ParentWaiting => "leave the promote or close waiting",
        PreviewEffect::PushMarkedRejected => "record its push as refused",
        PreviewEffect::RequestReleased => "release the request",
        PreviewEffect::HostPinned => "pin the host key",
        PreviewEffect::HostPinReplaced => "replace the host pin",
        PreviewEffect::ContextCreated => "create the editing context",
        PreviewEffect::IdAdopted => "adopt the item ID",
        PreviewEffect::SourceWritten => "write the corrected source",
        PreviewEffect::CheckpointCommitted => "commit the checkpoint",
        PreviewEffect::BranchRepublished => "push the deleted branch again at the local commit",
        PreviewEffect::HistoryFlagCleared => "clear the remote history flag",
        PreviewEffect::HistoryResolved => "record the context as never published",
        PreviewEffect::ContextSynchronized => "synchronize the editing branch with the remote",
        PreviewEffect::ClosureRecorded => "record the closure on the editing branch",
        PreviewEffect::PrimaryIntegrated => "merge the editing branch into primary",
        PreviewEffect::PrimaryPublished => "publish primary",
        PreviewEffect::RemoteBranchDeleted => "delete the editing branch on the remote",
        PreviewEffect::WorktreeRemoved => "remove the editing worktree",
        PreviewEffect::BranchDeleted => "delete the local editing branch",
        PreviewEffect::SetupRecorded => "record the setup",
        PreviewEffect::SetupBranchCommitted => "commit the setup on a branch",
        PreviewEffect::SetupBranchPublished => "publish the setup branch",
        PreviewEffect::SetupBranchDeletedRemotely => "delete the setup branch from the remote",
        PreviewEffect::SetupBranchDeleted => "delete the local setup branch",
        PreviewEffect::SetupRecordRemoved => "remove the setup record",
        PreviewEffect::RepositoryUnregistered => "take the repository out of the list",
        PreviewEffect::ContextPublished => "publish the editing branch",
        PreviewEffect::PullRequestLink => "record the pull request link",
        PreviewEffect::ClosureWithdrawn => "withdraw the closure from the editing branch",
    }
}
fn effects(effects: &Effects) -> String {
    let entries = [
        ("write", effects.write.as_str()),
        ("checkpoint", effects.checkpoint.as_str()),
        ("discovery", effects.discovery.as_str()),
        ("publication", effects.publication.as_str()),
        ("integration", effects.integration.as_str()),
        ("cleanup", effects.cleanup.as_str()),
    ];
    let mut values: Vec<String> = entries
        .into_iter()
        .filter(|(_, v)| *v != "not_requested")
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    if let Some(oid) = &effects.commit_oid {
        values.push(format!("commit={}", field(oid)));
    }
    if values.is_empty() {
        String::new()
    } else {
        format!("effects: {}\n", values.join(" "))
    }
}
fn metadata<T>(envelope: &Envelope<T>) -> String {
    let mut out = String::new();
    if let Some(id) = &envelope.request_id {
        out.push_str(&format!("request: {}\n", field(id)));
    }
    if let Some(id) = &envelope.operation_id {
        out.push_str(&format!("operation: {}\n", field(id)));
    }
    out.push_str(&effects(&envelope.effects));
    out
}
pub fn mutation_success(envelope: &Envelope<MutationDataDto>) -> Human {
    let mut stdout = if envelope.outcome == Outcome::Noop {
        "Already applied; nothing changed.\n".into()
    } else {
        format!("{}\n", field(&envelope.message))
    };
    stdout.push_str(&metadata(envelope));
    if let Some(data) = &envelope.data {
        stdout.push_str(&fields(data));
        stdout.push_str(&setup_lines(data));
    }
    Human {
        stdout,
        notes: vec![],
    }
}
/// A setup's answer, in words: how far the setup has come and the link that
/// opens its pull request. Nothing for any other data.
fn setup_lines(data: &MutationDataDto) -> String {
    if let MutationDataDto::SetupCancel(cancel) = data {
        let mut lines = String::new();
        if cancel.remote_branch == "kept" {
            lines.push_str("The setup branch on the remote is at another commit than the one set up, and was left.\n");
        }
        if cancel.local_branch == "kept" {
            lines.push_str("The local setup branch was left: it is at another commit than the one set up, or it is checked out.\n");
        }
        return lines;
    }
    let MutationDataDto::Setup(setup) = data else {
        return String::new();
    };
    let link = &setup.pull_request;
    let state = if setup.state == "published" {
        format!(
            "waiting for {} to merge into {}",
            field(&setup.branch),
            field(&link.target)
        )
    } else {
        "recorded, not published yet".to_owned()
    };
    let line = manyhands::forge::PullRequestLink {
        source: link.source.clone(),
        target: link.target.clone(),
        forge: None,
        url: link.url.clone(),
    }
    .human_line();
    format!("Setup: {state}\n{}\n", field(&line))
}
/// The lines of a busy answer that has the command's own data beside its
/// reason, which the verb's own output does not show: which lock it was.
pub fn busy_lines(reason: manyhands::repository::BusyReason) -> String {
    format!("Reason: {}\nhint: {}\n", reason.as_str(), reason.sentence())
}
pub fn failure_extra(envelope: &Envelope<MutationDataDto>, supplied: bool) -> String {
    let mut out = metadata(envelope);
    // A setup that the remote's primary already holds: the refusal names the
    // setup in its data, which no other refusal of the command does.
    let merged = envelope.command == "repo setup-cancel"
        && envelope.code == ResultCode::RecoveryRequired
        && matches!(envelope.data, Some(MutationDataDto::Setup(_)));
    if let Some(data) = &envelope.data {
        out.push_str(&fields(data));
        // A busy that no operation's row explains says which lock it was.
        if let MutationDataDto::Busy(busy) = data {
            out.push_str(&format!("hint: {}\n", busy.reason.sentence()));
        }
        // Its words say the setup is waiting for a merge, which is not so.
        if !merged {
            out.push_str(&setup_lines(data));
        }
    }
    if merged {
        out.push_str(
            "hint: a setup that the remote's primary already holds cannot be cancelled; run manyhands-cli poll once so that the repository finishes it\n",
        );
    }
    if supplied && envelope.code == ResultCode::TransportUnavailable {
        out.push_str("hint: if the passphrase was wrong, run the command again\n");
    }
    out
}
pub fn observation(dto: &HostObservationDto) -> Human {
    let mut stdout = fields(dto);
    if dto.pinned_algorithm.as_deref() != Some(dto.presented_algorithm.as_str())
        || dto.pinned_fingerprint.as_deref() != Some(dto.presented_fingerprint.as_str())
    {
        let authority = if dto.host.contains(':') {
            format!("[{}]:{}", dto.host, dto.port)
        } else {
            format!("{}:{}", dto.host, dto.port)
        };
        // Reconstruct public next-command fields only from the published DTO.
        let mut input = serde_json::json!({
            "authority": authority,
            "algorithm": dto.presented_algorithm,
            "fingerprint": dto.presented_fingerprint,
        });
        let verb = if let Some(old) = &dto.pinned_fingerprint {
            input["old_fingerprint"] = old.clone().into();
            "replace"
        } else {
            "approve"
        };
        // This compact JSON line is part of the human output's stable layout too.
        input.sort_all_objects();
        stdout.push_str(&format!("Input for host {verb}:\n{input}\n"));
    }
    Human {
        stdout,
        notes: vec![],
    }
}

pub fn request(dto: &RequestDto) -> Human {
    Human {
        stdout: fields(dto),
        notes: vec![],
    }
}
pub fn cancel(dto: &CancelDto) -> Human {
    let mut stdout = fields(dto);
    if dto.state == RequestState::Accepted && !dto.requested {
        stdout.push_str("This local command cannot be stopped after acceptance.\n");
    }
    Human {
        stdout,
        notes: vec![],
    }
}
#[cfg(test)]
#[path = "human_admin_tests.rs"]
mod tests;
