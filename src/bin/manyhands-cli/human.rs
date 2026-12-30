use super::approve::{FactoryApproveDto, WaitingFileDto};
use super::render::{Human, definition_field, field};
use manyhands::forge;
use manyhands::repository::{
    AgentCheckDto, AgentListDto, AgentShowDto, CommentListDto, CycleListDto,
    DefinitionGovernanceDto, DefinitionProblemDto, DependencyTreeDto, DependencyTreeNodeDto,
    DocumentFolderListDto, HostPinDto, HostPinListDto, IdentityDto, IndexStatusDto,
    ItemContextKind, ItemDto, ItemDtoKind, ItemListDto, KeyDto, KeyListDto, NewIdDto, OperationDto,
    OperationListDto, PlanDto, PollingStatusDto, ProblemDto, PublicKeyDto, Publication,
    QueueListDto, QueueRepositoryDto, QueueShowDto, RemoteDto, RemoteListDto,
    RepositoryInspectionDto, RepositoryListDto, RepositorySetupDto, TakeAlternativeDto,
    UnreadableRegistrationDto,
};
use manyhands::results::{OperationFailureCode, ProblemCode, ResultCode};

fn text(stdout: String) -> Human {
    Human {
        stdout,
        notes: Vec::new(),
    }
}

fn optional(value: Option<&str>) -> String {
    field(value.unwrap_or("-"))
}

/// `optional`, escaping format characters too (definition content).
fn definition_optional(value: Option<&str>) -> String {
    definition_field(value.unwrap_or("-"))
}

fn count(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

pub(super) fn incomplete(output: &mut Human, complete: bool) {
    if !complete {
        output.notes.push("The list is incomplete.".to_owned());
    }
}

pub(super) fn index_note(output: &mut Human, state: &str) {
    if matches!(state, "stale" | "never_refreshed") {
        output.notes.push(format!("Index is {state}."));
    }
}

pub fn repository_list(data: &RepositoryListDto) -> Human {
    let mut output = text(String::new());
    for item in &data.items {
        output.stdout.push_str(&format!(
            "{}  {}  configuration={}  index={}  problems={}",
            field(&item.root),
            item.accessibility.as_str(),
            item.configuration.state.as_str(),
            item.index.state.as_str(),
            item.problem_count
        ));
        if let Some(setup) = &item.setup {
            output
                .stdout
                .push_str(&format!("  setup={}", field(&setup.state)));
        }
        // Only a registration that does not publish says so.
        if item.publication == Publication::Off {
            output.stdout.push_str("  publication=off");
        }
        output.stdout.push('\n');
        index_note(&mut output, item.index.state.as_str());
    }
    incomplete(&mut output, data.complete);
    output
}

fn remote_line(data: &RemoteDto) -> String {
    format!(
        "{}  fetch={}  push={}  eligible={}  selected={}\n",
        field(&data.name),
        field(&data.fetch_location),
        field(&data.push_location),
        data.publication_eligible,
        data.selected_for_publication
    )
}

/// A pending setup: how far it has come, and the link that opens its pull
/// request.
fn setup_lines(setup: &RepositorySetupDto) -> String {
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
    // The link's own sentence is `PullRequestLink::human_line`; the parts it
    // reads are all the object carries.
    let line = forge::PullRequestLink {
        source: link.source.clone(),
        target: link.target.clone(),
        forge: None,
        url: link.url.clone(),
    }
    .human_line();
    format!("Setup: {state}\n{}\n", field(&line))
}

pub fn repository_inspection(data: &RepositoryInspectionDto) -> Human {
    let mut output = text(format!(
        "Root: {}\nSelected path: {}\nRegistered: {}\nHead branch: {}\nLocal branches: {}\nConfiguration: {}\nPrimary branch: {}\nPublication remote: {}\nIdentity: {}\n",
        field(&data.root),
        field(&data.selected_path),
        data.registered,
        optional(data.head_branch.as_deref()),
        data.local_branches
            .iter()
            .map(|branch| field(branch))
            .collect::<Vec<_>>()
            .join(", "),
        data.configuration.state.as_str(),
        optional(data.configuration.primary_branch.as_deref()),
        optional(data.configuration.publication_remote.as_deref()),
        data.identity_state.as_str()
    ));
    if let Some(integration) = &data.configuration.integration {
        output
            .stdout
            .push_str(&format!("Integration: {}\n", field(integration)));
    }
    if let Some(forge) = &data.configuration.forge {
        // A template-only setting names no kind: its template says which.
        if let Some(name) = forge.kind.as_ref().or(forge.pull_request_url.as_ref()) {
            output.stdout.push_str(&format!("Forge: {}\n", field(name)));
        }
    }
    // Only a registration that does not publish says so.
    if data.publication == Some(Publication::Off) {
        output.stdout.push_str("Publication: off\n");
    }
    if let Some(setup) = &data.setup {
        output.stdout.push_str(&setup_lines(setup));
    }
    for problem in &data.configuration.problems {
        output.stdout.push_str(&format!(
            "Problem: {} {}\n",
            problem.code.as_str(),
            optional(problem.path.as_deref())
        ));
    }
    for remote in &data.remotes {
        output.stdout.push_str(&remote_line(remote));
    }
    for operation in &data.operations {
        output
            .stdout
            .push_str(&format!("Operation: {}", operation_line(operation)));
    }
    for outstanding in &data.pull_requests {
        let link = forge::PullRequestLink {
            source: outstanding.pull_request.source.clone(),
            target: outstanding.pull_request.target.clone(),
            forge: None,
            url: outstanding.pull_request.url.clone(),
        };
        output.stdout.push_str(&format!(
            "Pull request: {} {} {}: {}\n",
            outstanding.kind.as_str(),
            field(&outstanding.id),
            optional(outstanding.slug.as_deref()),
            field(&link.human_line())
        ));
    }
    output
}

pub fn identity(data: &IdentityDto) -> Human {
    text(format!(
        "Name: {}\nEmail: {}\nSource: {}\nInitials: {}\nInitials source: {}\n",
        optional(data.name.as_deref()),
        optional(data.email.as_deref()),
        data.source.as_str(),
        optional(data.initials.as_deref()),
        data.initials_source.as_str()
    ))
}

pub fn remote_list(data: &RemoteListDto) -> Human {
    let mut output = text(data.items.iter().map(remote_line).collect());
    incomplete(&mut output, data.complete);
    output
}

pub fn key_list(data: &KeyListDto) -> Human {
    let mut output = text(
        data.items
            .iter()
            .map(|key| {
                format!(
                    "{}  {}  {}  {}  {}\n",
                    field(&key.id),
                    field(&key.label),
                    key.ownership.as_str(),
                    if key.selected { "selected" } else { "-" },
                    optional(key.fingerprint.as_deref())
                )
            })
            .collect(),
    );
    incomplete(&mut output, data.complete);
    output
}

pub fn key_show(data: &KeyDto) -> Human {
    text(format!(
        "ID: {}\nLabel: {}\nOwnership: {}\nSelected: {}\nFingerprint: {}\nPrivate source: {}\nPublic metadata: {}\nPrivate key path: {}\nPublic key path: {}\n",
        field(&data.id),
        field(&data.label),
        data.ownership.as_str(),
        data.selected,
        optional(data.fingerprint.as_deref()),
        data.private_source_state.as_str(),
        data.public_metadata_state.as_str(),
        field(&data.private_key_path),
        optional(data.public_key_path.as_deref())
    ))
}

pub fn public_key(data: &PublicKeyDto) -> Human {
    text(format!("{}\n", data.public_key))
}

fn authority(data: &HostPinDto) -> String {
    if data.host.contains(':') {
        format!("[{}]:{}", field(&data.host), data.port)
    } else {
        format!("{}:{}", field(&data.host), data.port)
    }
}

pub fn host_list(data: &HostPinListDto) -> Human {
    let mut output = text(
        data.items
            .iter()
            .map(|pin| {
                format!(
                    "{}  {}  {}\n",
                    authority(pin),
                    field(&pin.pinned_algorithm),
                    field(&pin.pinned_fingerprint)
                )
            })
            .collect(),
    );
    incomplete(&mut output, data.complete);
    if data.reapproval_required {
        output
            .notes
            .push("Host pin reapproval is required.".to_owned());
    }
    output
}

pub fn host_inspect(data: &HostPinDto) -> Human {
    text(format!(
        "Authority: {}\nPinned algorithm: {}\nPinned fingerprint: {}\nReapproval required: {}\n",
        authority(data),
        field(&data.pinned_algorithm),
        field(&data.pinned_fingerprint),
        data.reapproval_required
    ))
}

pub fn index_status(data: &IndexStatusDto) -> Human {
    let mut output = text(format!(
        "State: {}\nRefreshed at: {}\nContexts: {}\nItems: {}\nProblems: {}\n",
        data.state.as_str(),
        optional(data.refreshed_at.as_deref()),
        count(data.context_count),
        count(data.item_count),
        count(data.problem_count)
    ));
    for problem in &data.problems {
        output.stdout.push_str(&format!(
            "Problem: {} {} {}\n",
            problem.code.as_str(),
            optional(problem.worktree.as_deref()),
            optional(problem.path.as_deref())
        ));
        if problem.code == ProblemCode::ContextProblem {
            output
                .stdout
                .push_str(&format!("Guidance: {}\n", field(problem.guidance())));
        }
    }
    for operation in &data.pending_operations {
        output.stdout.push_str(&operation_line(operation));
    }
    index_note(&mut output, data.state.as_str());
    output
}

pub fn polling_status(data: &PollingStatusDto) -> Human {
    text(format!(
        "Enabled: {}\nPaused: {}\nInterval seconds: {}\nBackoff seconds: {}\nRecovery suspended: {}\nLatest outcome: {}\nLatest observed at: {}\nActive operation ID: {}\nNext eligible at: {}\n",
        data.enabled,
        data.paused,
        data.interval_seconds,
        count(data.backoff_seconds),
        data.recovery_suspended,
        optional(data.latest_outcome.map(|value| value.as_str())),
        optional(data.latest_observed_at.as_deref()),
        optional(data.active_operation_id.as_deref()),
        optional(data.next_eligible_at.as_deref())
    ))
}

fn operation_line(data: &OperationDto) -> String {
    // A conflict is listed as one, with the commands that deal with it.
    let conflict = if data.failure_code == Some(OperationFailureCode::ConflictPending) {
        "  conflict: conflict show, then conflict resolve or conflict abandon"
    } else {
        ""
    };
    format!(
        "{}  {}  {}  {}  next={}{conflict}\n",
        optional(data.operation_id.as_deref()),
        data.family.as_str(),
        data.action.as_str(),
        field(&data.state),
        optional(data.next_action.map(|value| value.as_str()))
    )
}

pub fn operation_list(data: &OperationListDto) -> Human {
    let mut output = text(data.items.iter().map(operation_line).collect());
    incomplete(&mut output, data.complete);
    output
}

pub fn operation_show(data: &OperationDto) -> Human {
    let detail = data
        .failure_detail
        .as_deref()
        .map(|detail| format!("Failure detail: {}\n", field(detail)))
        .unwrap_or_default();
    text(format!(
        "Operation ID: {}\nFamily: {}\nOwner: {}\nAction: {}\nState: {}\nCompleted step: {}\nNext action: {}\nItem ID: {}\nKey ID: {}\nWorktree: {}\nUpdated at: {}\nFailure code: {}\n{}",
        optional(data.operation_id.as_deref()),
        data.family.as_str(),
        data.owner.as_str(),
        data.action.as_str(),
        field(&data.state),
        optional(data.completed_step.as_deref()),
        optional(data.next_action.map(|value| value.as_str())),
        optional(data.item_id.as_deref()),
        optional(data.key_id.as_deref()),
        optional(data.worktree.as_deref()),
        optional(data.updated_at.as_deref()),
        optional(data.failure_code.map(|value| value.as_str())),
        detail
    ))
}

pub fn new_id(data: &NewIdDto) -> Human {
    Human {
        stdout: format!("{}\n", data.id),
        notes: Vec::new(),
    }
}

fn nonconforming(path: &str, problems: &[ProblemDto]) -> String {
    format!(
        "nonconforming  {}  {}\n",
        field(path),
        problems
            .iter()
            .map(|problem| problem.code.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn item_line(item: &ItemDto) -> String {
    if let Some(id) = &item.id
        && item.context.kind == ItemContextKind::Invalid
    {
        // Only its branch holds it, and its worktree needs repair.
        return format!(
            "{}  needs repair  {}  {}\n",
            field(id),
            field(&item.path),
            problem_codes(&item.problems)
        );
    }
    if let Some(id) = &item.id {
        let closure = if item.kind == ItemDtoKind::Ticket {
            format!(
                "{}  ",
                optional(item.closure.as_ref().map(|closure| closure.state.as_str()))
            )
        } else {
            String::new()
        };
        format!(
            "{}  {}  {}{}  {}\n",
            field(id),
            optional(item.slug.as_deref()),
            closure,
            optional(item.status.as_deref()),
            optional(item.title.as_deref())
        )
    } else {
        nonconforming(&item.path, &item.problems)
    }
}

fn problem_codes(problems: &[ProblemDto]) -> String {
    problems
        .iter()
        .map(|problem| problem.code.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// One `Problem:` line for each problem, and under a `context_problem` the
/// guidance of its reason, which is what a person needs to repair it.
fn problem_lines(problems: &[ProblemDto]) -> String {
    let mut lines = String::new();
    for problem in problems {
        lines.push_str(&format!(
            "Problem: {} {}\n",
            problem.code.as_str(),
            optional(problem.path.as_deref())
        ));
        if problem.code == ProblemCode::ContextProblem {
            lines.push_str(&format!("Guidance: {}\n", field(problem.guidance())));
        }
    }
    lines
}

pub fn item_list(data: &ItemListDto) -> Human {
    let mut output = text(data.items.iter().map(item_line).collect());
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

pub fn item_show(data: &ItemDto) -> Human {
    let mut output = text(format!(
        "ID: {}\nKind: {}\nPath: {}\nTitle: {}\n",
        optional(data.id.as_deref()),
        data.kind.as_str(),
        field(&data.path),
        optional(data.title.as_deref()),
    ));
    if let Some(merged_at) = &data.merged_at {
        output
            .stdout
            .push_str(&format!("Merged at: {}\n", field(merged_at)));
    }
    output.stdout.push_str(&format!(
        "Slug: {}\nType: {}\nStatus: {}\nProject: {}\nTeam: {}\n",
        optional(data.slug.as_deref()),
        optional(data.ticket_type.as_deref()),
        optional(data.status.as_deref()),
        optional(data.project.as_deref()),
        optional(data.team.as_deref())
    ));
    if data.kind == ItemDtoKind::Ticket {
        let fields = &data.fields;
        let priority = fields.priority.map(|priority| priority.to_string());
        output.stdout.push_str(&format!(
            "Queue: {}\nPriority: {}\nAssignee: {}\n",
            optional(fields.queue.as_deref()),
            optional(priority.as_deref()),
            optional(fields.assignee.as_deref())
        ));
        if fields.worker.is_some() {
            output.stdout.push_str(&format!(
                "Worker: {}\nWorker since: {}\n",
                optional(fields.worker.as_deref()),
                optional(fields.worker_since.as_deref())
            ));
        }
    }
    // Sorted here: the map's own order depends on `serde_json`'s features.
    let mut metadata: Vec<_> = data.unknown_metadata.iter().collect();
    metadata.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
    for (key, value) in metadata {
        let value = serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned());
        output
            .stdout
            .push_str(&format!("Metadata: {} = {}\n", field(key), field(&value)));
    }
    if let Some(closure) = &data.closure {
        output.stdout.push_str(&format!(
            "Closure: {}\nClosed at: {}\nClosed by: {}\n",
            closure.state.as_str(),
            optional(closure.closed_at.as_deref()),
            optional(closure.closed_by.as_deref())
        ));
        if let Some(merged_at) = &closure.merged_at {
            output
                .stdout
                .push_str(&format!("Merged at: {}\n", field(merged_at)));
        }
        if let Some(publication) = closure.publication {
            output
                .stdout
                .push_str(&format!("Publication: {}\n", publication.as_str()));
        }
    }
    if let Some(link) = &data.pull_request {
        let link = forge::PullRequestLink {
            source: link.source.clone(),
            target: link.target.clone(),
            forge: None,
            url: link.url.clone(),
        };
        output
            .stdout
            .push_str(&format!("{}\n", field(&link.human_line())));
    }
    output.stdout.push_str(&format!(
        "Context: {}\nBranch: {}\nWorktree: {}\nChanged at: {}\nIndex: {}\n",
        data.context.kind.as_str(),
        optional(data.context.branch.as_deref()),
        field(&data.context.worktree),
        optional(data.changed_at.as_deref()),
        data.index.state.as_str()
    ));
    if data.id.is_none() {
        output.stdout.push_str("State: nonconforming\n");
    }
    output.stdout.push_str(&problem_lines(&data.problems));
    output.stdout.push('\n');
    // This is the explicitly requested content: preserve it byte-for-byte,
    // including control characters and the presence/absence of a final newline.
    let content = if data.id.is_some() {
        &data.body
    } else {
        &data.source
    };
    output
        .stdout
        .push_str(content.as_deref().unwrap_or_default());
    index_note(&mut output, data.index.state.as_str());
    output
}

pub fn folder_list(data: &DocumentFolderListDto) -> Human {
    let mut output = text(
        data.items
            .iter()
            .map(|folder| {
                format!(
                    "{}{}\n",
                    field(&folder.path),
                    if folder.empty { "  empty" } else { "" }
                )
            })
            .collect(),
    );
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

/// Reply levels that indent; deeper ones print their level instead, so the
/// output stays linear in the number of comments.
const COMMENT_INDENT_LEVELS: u32 = 8;

pub fn comment_list(data: &CommentListDto) -> Human {
    let mut output = text(String::new());
    for comment in &data.items {
        for _ in 0..comment.depth.min(COMMENT_INDENT_LEVELS) {
            output.stdout.push_str("  ");
        }
        if comment.depth > COMMENT_INDENT_LEVELS {
            output
                .stdout
                .push_str(&format!("[depth {}] ", comment.depth));
        }
        if let Some(id) = &comment.id {
            output.stdout.push_str(&format!(
                "{}  {}  {}\n",
                field(id),
                optional(comment.author.as_deref()),
                optional(comment.created_at.as_deref())
            ));
        } else {
            output
                .stdout
                .push_str(&nonconforming(&comment.path, &comment.problems));
        }
    }
    output.stdout.push_str(&problem_lines(&data.problems));
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

fn reason_line(code: &str, ids: &[String], complete: bool) -> String {
    format!(
        "{code}: {}{}\n",
        ids.iter()
            .map(|id| field(id))
            .collect::<Vec<_>>()
            .join(", "),
        if complete { "" } else { " (incomplete)" },
    )
}

pub fn ticket_blocked(data: &ItemListDto) -> Human {
    let mut output = text(String::new());
    for item in &data.items {
        output.stdout.push_str(&item_line(item));
        if let Some(readiness) = &item.readiness {
            for reason in &readiness.reasons {
                output.stdout.push_str("  ");
                output.stdout.push_str(&reason_line(
                    reason.code.as_str(),
                    &reason.ids,
                    reason.complete,
                ));
            }
        }
    }
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

fn dependency_line(node: &DependencyTreeNodeDto) -> String {
    let mut line = String::new();
    for _ in 0..node.depth {
        line.push_str("  ");
    }
    line.push_str(&format!(
        "{}  {}  {}  {}{}{}\n",
        field(&node.id),
        optional(node.slug.as_deref()),
        node.state.as_str(),
        optional(node.title.as_deref()),
        if node.repeated { " (repeated)" } else { "" },
        if node.truncated { " (truncated)" } else { "" },
    ));
    line
}

pub fn ticket_deps(data: &DependencyTreeDto) -> Human {
    let mut output = text(dependency_line(&data.ticket));
    for (heading, nodes) in [
        ("Dependencies:", &data.dependencies),
        ("Dependents:", &data.dependents),
    ] {
        if !nodes.is_empty() {
            output.stdout.push_str(heading);
            output.stdout.push('\n');
            for node in nodes {
                output.stdout.push_str(&dependency_line(node));
            }
        }
    }
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

pub fn ticket_cycles(data: &CycleListDto) -> Human {
    let mut output = text(String::new());
    for cycle in &data.items {
        output.stdout.push_str(&format!(
            "{}: {}\n",
            cycle.kind.as_str(),
            cycle
                .ids
                .iter()
                .map(|id| field(id))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

pub fn ticket_plan(data: &PlanDto) -> Human {
    let mut output = text(String::new());
    for batch in &data.batches {
        output.stdout.push_str(&format!("Batch {}:\n", batch.batch));
        for item in &batch.items {
            output.stdout.push_str("  ");
            output.stdout.push_str(&item_line(item));
        }
    }
    if !data.unplannable.is_empty() {
        output.stdout.push_str("Unplannable:\n");
        for item in &data.unplannable {
            output.stdout.push_str("  ");
            output.stdout.push_str(&item_line(&item.ticket));
            for reason in &item.reasons {
                output.stdout.push_str("    ");
                output.stdout.push_str(&reason_line(
                    reason.code.as_str(),
                    &reason.ids,
                    reason.complete,
                ));
            }
        }
    }
    index_note(&mut output, data.index.state.as_str());
    incomplete(&mut output, data.complete);
    output
}

/// A list as one escaped, comma-separated text, `-` for none.
fn joined(values: &[String]) -> String {
    if values.is_empty() {
        "-".to_owned()
    } else {
        values
            .iter()
            .map(|value| definition_field(value))
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn flag(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "true",
        Some(false) => "false",
        None => "-",
    }
}

fn problem_line(indent: &str, problem: &DefinitionProblemDto) -> String {
    format!(
        "{indent}problem  {}  {}  {}\n",
        definition_field(&problem.path),
        problem.code,
        definition_optional(problem.key.as_deref())
    )
}

fn governance_lines(governance: &DefinitionGovernanceDto) -> String {
    let mut lines = format!(
        "governance  {}  complete={}  sources={}",
        governance.state,
        governance.complete,
        joined(&governance.sources)
    );
    if let Some(code) = governance.code {
        lines.push_str(&format!("  code={}", code.as_str()));
    }
    lines.push('\n');
    if !governance.unreadable.is_empty() {
        lines.push_str(&format!("unreadable  {}\n", joined(&governance.unreadable)));
    }
    lines
}

pub fn agent_list(data: &AgentListDto) -> Human {
    let mut output = text(String::new());
    for file in &data.files {
        output.stdout.push_str(&format!(
            "file  {}  digest={}  published={}  problems={}\n",
            definition_field(&file.path),
            definition_optional(file.digest.as_deref()),
            flag(file.published),
            file.problems.len()
        ));
        for problem in &file.problems {
            output.stdout.push_str(&problem_line("  ", problem));
        }
    }
    if let Some(workflow) = &data.workflow {
        output.stdout.push_str(&format!(
            "workflow  statuses={}  approval={}  reserved_statuses={}  reserved_fields={}  serves={}\n",
            joined(&workflow.statuses),
            definition_field(&workflow.approval),
            joined(&workflow.reserved_statuses),
            joined(&workflow.reserved_fields),
            joined(&workflow.serves)
        ));
        for queue in &workflow.queues {
            output.stdout.push_str(&format!(
                "queue  {}  owner={}\n",
                definition_field(&queue.name),
                definition_field(&queue.owner)
            ));
        }
        for action in &workflow.actions {
            output.stdout.push_str(&format!(
                "action  {}  {}\n",
                definition_field(&action.status),
                action.action
            ));
        }
    }
    for agent in &data.agents {
        output.stdout.push_str(&format!(
            "agent  {}  harness={}  model={}  valid={}\n",
            definition_field(&agent.name),
            definition_optional(agent.harness.as_deref()),
            definition_optional(agent.model.as_deref()),
            agent.valid
        ));
    }
    output.stdout.push_str(&governance_lines(&data.governance));
    for covered in &data.covers {
        output.stdout.push_str(&format!(
            "covers  {}  {}\n",
            definition_field(&covered.root),
            covered.state
        ));
    }
    governance_note(&mut output, &data.governance);
    output
}

/// A judgement made while a registration could not be read says so.
fn governance_note(output: &mut Human, governance: &DefinitionGovernanceDto) {
    if !governance.complete {
        output
            .notes
            .push("Governance is incomplete: a registration could not be read.".to_owned());
    }
}

/// One alternative's stated conditions, as `name=value` words.
fn take_words(alternative: &TakeAlternativeDto) -> String {
    let mut words = Vec::new();
    let mut list = |name: &str, values: &Option<Vec<String>>| {
        if let Some(values) = values {
            words.push(format!("{name}={}", joined(values)));
        }
    };
    list("queue", &alternative.queue);
    list("status", &alternative.status);
    list("type", &alternative.ticket_type);
    list("project", &alternative.project);
    list("team", &alternative.team);
    list("assignee", &alternative.assignee);
    if alternative.no_assignee == Some(true) {
        words.push("no_assignee=true".to_owned());
    }
    if let Some(priority) = &alternative.priority {
        let priority: Vec<String> = priority.iter().map(u32::to_string).collect();
        words.push(format!("priority={}", priority.join(",")));
    }
    if let Some(metadata) = &alternative.metadata {
        let pairs: Vec<String> = metadata
            .iter()
            .map(|pair| {
                format!(
                    "{}={}",
                    definition_field(&pair.key),
                    definition_field(&pair.value)
                )
            })
            .collect();
        words.push(format!("metadata={}", pairs.join(",")));
    }
    if alternative.person_commented_since == Some(true) {
        words.push("person_commented_since=true".to_owned());
    }
    if let Some(agent) = &alternative.changed_since {
        words.push(format!("changed_since={}", definition_field(agent)));
    }
    words.join("  ")
}

pub fn agent_show(data: &AgentShowDto) -> Human {
    let mut output = text(format!(
        "Name: {}\nHarness: {}\nModel: {}\nMay set: {}\nDigest: {}\nObservation: {}\nPublished: {}\nValid: {}\n",
        definition_field(&data.name),
        definition_optional(data.harness.as_deref()),
        definition_optional(data.model.as_deref()),
        data.may_set
            .as_deref()
            .map_or_else(|| "-".to_owned(), joined),
        definition_optional(data.digest.as_deref()),
        definition_optional(data.observation.as_deref()),
        flag(data.published),
        data.valid
    ));
    for (index, alternative) in data.take.iter().flatten().enumerate() {
        output.stdout.push_str(&format!(
            "Take {}: {}\n",
            index + 1,
            take_words(alternative)
        ));
    }
    for problem in &data.problems {
        output.stdout.push_str(&problem_line("", problem));
    }
    if let Some(body) = &data.body {
        output.stdout.push_str("Body:\n");
        // Line by line, so that no control character in the prompt reaches
        // the terminal and the lines stay lines.
        for line in body.strip_suffix('\n').unwrap_or(body).split('\n') {
            output
                .stdout
                .push_str(&format!("  {}\n", definition_field(line)));
        }
    }
    output
}

pub fn agent_check(data: &AgentCheckDto) -> Human {
    let mut output = text(format!("valid  {}\n", data.valid));
    for problem in &data.problems {
        output.stdout.push_str(&problem_line("", problem));
    }
    output.stdout.push_str(&governance_lines(&data.governance));
    governance_note(&mut output, &data.governance);
    output
}

/// One repository of a queue as a line: its root, whether the queue is
/// declared there with its owners, and its count of open tickets.
fn queue_repository_line(entry: &QueueRepositoryDto) -> String {
    format!(
        "  {}  declared={}  owners={}  open={}\n",
        definition_field(&entry.root),
        entry.declared,
        joined(&entry.owners),
        entry.open
    )
}

/// The registrations a queue read could not read, one line each, and the
/// note that the others are all it gives.
fn unreadable_registrations(output: &mut Human, unreadable: &[UnreadableRegistrationDto]) {
    for registration in unreadable {
        output.stdout.push_str(&format!(
            "unreadable  {}  code={}\n",
            definition_field(&registration.root),
            registration.code.as_str()
        ));
    }
    if !unreadable.is_empty() {
        output
            .notes
            .push("A registration could not be read: its queues are not listed.".to_owned());
    }
}

pub fn queue_list(data: &QueueListDto) -> Human {
    let mut output = text(String::new());
    for queue in &data.queues {
        output
            .stdout
            .push_str(&format!("queue  {}\n", definition_field(&queue.name)));
        for entry in &queue.repositories {
            output.stdout.push_str(&queue_repository_line(entry));
        }
    }
    unreadable_registrations(&mut output, &data.unreadable);
    output
}

pub fn queue_show(data: &QueueShowDto) -> Human {
    let mut output = text(format!("queue  {}\n", definition_field(&data.name)));
    for entry in &data.repositories {
        output.stdout.push_str(&queue_repository_line(entry));
    }
    for ticket in &data.tickets {
        output.stdout.push_str(&format!(
            "ticket  {}  {}  {}  {}  priority={}  assignee={}  worker={}  {}{}  {}\n",
            definition_field(&ticket.id),
            definition_optional(ticket.slug.as_deref()),
            definition_optional(ticket.status.as_deref()),
            ticket.readiness.as_str(),
            ticket
                .priority
                .map_or_else(|| "-".to_owned(), |priority| priority.to_string()),
            definition_optional(ticket.assignee.as_deref()),
            definition_optional(ticket.worker.as_deref()),
            if ticket.closing { "closing  " } else { "" },
            definition_field(&ticket.root),
            definition_optional(ticket.title.as_deref()),
        ));
    }
    unreadable_registrations(&mut output, &data.unreadable);
    output
}

/// One waiting or approved file: its change, digest, source, path and
/// roots on a line, then its diff line by line, each escaped, so that no
/// control character of a file reaches the terminal (ruling 0-2).
fn approval_entry(output: &mut Human, label: &str, entry: &WaitingFileDto) {
    output.stdout.push_str(&format!(
        "{label}  {}  {}  {}  {}  roots={}\n",
        entry.change,
        entry.digest,
        definition_field(&entry.source),
        definition_field(&entry.path),
        joined(&entry.roots),
    ));
    // Split at the newline only, so a carriage return reaches `field` and
    // prints escaped: a change to a line's ending is not an identical pair.
    for line in entry.diff.split_terminator('\n') {
        output
            .stdout
            .push_str(&format!("  {}\n", definition_field(line)));
    }
}

pub fn factory_approve(data: &FactoryApproveDto, code: ResultCode) -> Human {
    let mut output = text(format!(
        "factory directory  {}  exists={}\n",
        definition_optional(data.factory_directory.path.as_deref()),
        data.factory_directory.exists
    ));
    if code == ResultCode::AlreadyApplied {
        output.stdout.push_str("Already approved: nothing to do.\n");
    }
    for entry in &data.approved {
        approval_entry(&mut output, "approved", entry);
    }
    for entry in &data.waiting {
        approval_entry(&mut output, "waiting", entry);
    }
    for unread in &data.unread {
        output.stdout.push_str(&format!(
            "unread  {}  reason={}  code={}\n",
            definition_field(&unread.root),
            unread.reason,
            unread.code.unwrap_or("-"),
        ));
    }
    if !data.waiting.is_empty() {
        output.notes.push(
            "Approve what is waiting with factory approve --digest <digest>, after reading its diff."
                .to_owned(),
        );
    }
    output
}

#[cfg(test)]
#[path = "human_tests.rs"]
mod tests;
