//! `conflict show`'s read, `RepositoryService::show_conflict`: the
//! design's "Required outcomes: conflict states" table, one
//! `c4_conflict_read_` case per row, and the cases of Review Focus 2,
//! R-5, R-11, R-12 and R-40.
//!
//! A raw peer clone makes the remote diverge, as a second user would. The
//! repaired and refused rows repair the merge with the Git steps of
//! `install_repair` and `refused_false_repairs`
//! (`tests/remote_merge_recovery.rs`). A resolution is stopped part way
//! by a library failure point, on a service of its own opened on the
//! same data directory.
//!
//! Every read is checked against the published schema, and what it
//! renders, but for the sides it was asked for, is scanned for the
//! world's private material. `request_id` names the request whose
//! resolution attempt is unfinished, which `conflict resolve` records
//! (R-35); it is null in every other row, and for an attempt the library
//! was called for directly, which is no request's.

use std::path::Path;

use serde_json::Value;

use super::*;

pub(crate) const CASES: &[ssh_harness::Case] = &[
    ("c4_conflict_read_canonical", c4_conflict_read_canonical),
    (
        "c4_conflict_read_noncanonical_or_structural",
        c4_conflict_read_noncanonical_or_structural,
    ),
    (
        "c4_conflict_read_incompatible_closures",
        c4_conflict_read_incompatible_closures,
    ),
    (
        "c4_conflict_read_markers_removed",
        c4_conflict_read_markers_removed,
    ),
    (
        "c4_conflict_read_resolution_prepared",
        c4_conflict_read_resolution_prepared,
    ),
    (
        "c4_conflict_read_commit_prepared",
        c4_conflict_read_commit_prepared,
    ),
    ("c4_conflict_read_resolved", c4_conflict_read_resolved),
    (
        "c4_conflict_read_resolved_then_saved",
        c4_conflict_read_resolved_then_saved,
    ),
    ("c4_conflict_read_repaired", c4_conflict_read_repaired),
    (
        "c4_conflict_read_repair_refused",
        c4_conflict_read_repair_refused,
    ),
    (
        "c4_conflict_read_repair_beside_a_lock",
        c4_conflict_read_repair_beside_a_lock,
    ),
    (
        "c4_conflict_read_invalid_configuration",
        c4_conflict_read_invalid_configuration,
    ),
    (
        "c4_conflict_read_merge_aborted",
        c4_conflict_read_merge_aborted,
    ),
    ("c4_conflict_read_cancelled", c4_conflict_read_cancelled),
    (
        "c4_conflict_abandon_a_comment_stays_saved_and_nothing_stale_is_listed",
        c4_conflict_abandon_a_comment_stays_saved_and_nothing_stale_is_listed,
    ),
    (
        "c4_conflict_abandon_conformance",
        c4_conflict_abandon_conformance,
    ),
    (
        "c4_conflict_abandon_frees_the_repository_and_the_divergence_remains",
        c4_conflict_abandon_frees_the_repository_and_the_divergence_remains,
    ),
    ("c4_conflict_read_complete", c4_conflict_read_complete),
    ("c4_conflict_read_busy", c4_conflict_read_busy),
    (
        "c4_conflict_read_unknown_operation",
        c4_conflict_read_unknown_operation,
    ),
    (
        "c4_conflict_read_not_a_synchronization",
        c4_conflict_read_not_a_synchronization,
    ),
    ("c4_conflict_read_local_sync", c4_conflict_read_local_sync),
    (
        "c4_conflict_read_comment_operation",
        c4_conflict_read_comment_operation,
    ),
    (
        "c4_conflict_read_writes_nothing",
        c4_conflict_read_writes_nothing,
    ),
    // Left out on Windows (R-6: the harness has no ignored cases): Windows
    // cannot name a file with a control byte, so no conflict holds one there,
    // and a case that returned early would save no privacy probes.
    #[cfg(not(windows))]
    (
        "c4_conflict_read_hostile_path",
        c4_conflict_read_hostile_path,
    ),
    // Left out off Linux (R-6: the harness has no ignored cases): only Linux
    // names a file with every one of the bytes it reads back. macOS refuses
    // the byte that is no UTF-8, and Windows the control byte and the
    // backslash, so the case would save no privacy probes there.
    #[cfg(target_os = "linux")]
    (
        "c4_conflict_read_display_path",
        c4_conflict_read_display_path,
    ),
];

const MAIN: &str = "refs/heads/main";
const SCHEMA: &str = "conflict.schema.json";
/// The request that brings primary up to the server, or publishes the
/// item's editing branch, before a case diverges.
const SETUP: &str = "01ARZ3NDEKTSV4RRFFQ69G5FY0";
/// The ticket a primary-branch case keeps on primary.
const TICKET: &str = merging::PRIMARY_TICKET;
/// A file that is no canonical content.
const PLAIN: &str = "conflict";
/// The comment a case adds to the world's item.
const COMMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC1";
const REGULAR: u32 = 0o100644;
const EXECUTABLE: u32 = 0o100755;
/// A path holding a terminal escape sequence and a newline (Review Focus
/// 2).
#[cfg(not(windows))]
const HOSTILE_PATH: &[u8] = b"hostile-\x1b[31mred\nline.txt";
/// R-11's four kinds of byte: a control byte, a backslash, a non-ASCII
/// UTF-8 character and a byte that is no UTF-8.
#[cfg(target_os = "linux")]
const DISPLAY_PATH: &[u8] = b"display-\x01-\\-\xc3\xa9-\xff.txt";
#[cfg(target_os = "linux")]
const DISPLAYED: &str = "display-\\x01-\\\\-\\xc3\\xa9-\\xff.txt";

/// One file of a commit.
struct File<'a> {
    path: &'a [u8],
    bytes: &'a [u8],
    mode: u32,
}

fn file<'a>(path: &'a str, bytes: &'a [u8]) -> File<'a> {
    File {
        path: path.as_bytes(),
        bytes,
        mode: REGULAR,
    }
}

/// A regular file at a path given as its raw bytes.
#[cfg(not(windows))]
fn raw_file(path: &'static [u8], bytes: &'static [u8]) -> File<'static> {
    File {
        path,
        bytes,
        mode: REGULAR,
    }
}

/// A world with a trusted server.
fn world() -> Result<World, FixtureError> {
    let w = World::new()?;
    approve(&w)?;
    Ok(w)
}

/// A commit of `files` over `base`'s tree, whose parents are `parents`.
/// No reference moves.
fn commit_files(
    repo: &git2::Repository,
    base: git2::Oid,
    parents: &[git2::Oid],
    files: &[File<'_>],
) -> git2::Oid {
    let mut index = git2::Index::new().unwrap();
    index
        .read_tree(&repo.find_commit(base).unwrap().tree().unwrap())
        .unwrap();
    for file in files {
        index
            .add(&git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: file.mode,
                uid: 0,
                gid: 0,
                file_size: 0,
                id: repo.blob(file.bytes).unwrap(),
                flags: 0,
                flags_extended: 0,
                path: file.path.to_vec(),
            })
            .unwrap();
    }
    let tree = repo.find_tree(index.write_tree_to(repo).unwrap()).unwrap();
    let parents: Vec<git2::Commit<'_>> = parents
        .iter()
        .map(|parent| repo.find_commit(*parent).unwrap())
        .collect();
    let parents: Vec<&git2::Commit<'_>> = parents.iter().collect();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    repo.commit(
        None,
        &signature,
        &signature,
        "owned fixture child",
        &tree,
        &parents,
    )
    .unwrap()
}

/// Commits `files` on primary in the clone's worktree, which is left
/// clean.
fn local_commit(w: &World, files: &[File<'_>]) -> git2::Oid {
    let repo = w.repo().unwrap();
    let parent = repo.refname_to_id(MAIN).unwrap();
    let new = commit_files(&repo, parent, &[parent], files);
    repo.checkout_tree(
        &repo.find_object(new, None).unwrap(),
        Some(git2::build::CheckoutBuilder::new().safe()),
    )
    .unwrap();
    repo.reference(MAIN, new, true, "owned fixture advance")
        .unwrap();
    new
}

/// The peer commits `files` on primary, and pushes it to the server.
fn remote_commit(w: &World, files: &[File<'_>]) -> git2::Oid {
    let parent = w.peer.refname_to_id(MAIN).unwrap();
    let new = commit_files(&w.peer, parent, &[parent], files);
    w.peer.reference(MAIN, new, true, "fixture").unwrap();
    push_peer(&w.peer, &w.server, MAIN).unwrap();
    new
}

/// Gives primary `base` on both clones, by the peer and a `repo sync`,
/// unless it is empty; then has the clone change it with `local` and
/// the peer with `incoming`. Returns the two tips.
fn diverge(
    w: &World,
    base: &[File<'_>],
    local: &[File<'_>],
    incoming: &[File<'_>],
) -> (git2::Oid, git2::Oid) {
    if !base.is_empty() {
        remote_commit(w, base);
        assert_current(&execute(w, SETUP, repo_sync(w)));
    }
    (local_commit(w, local), remote_commit(w, incoming))
}

/// `repo sync` under `REQUEST_1`, which stops on the conflict: its
/// operation, and the next step it gave.
fn stop(w: &World) -> (OperationId, ConflictNextAction) {
    let stopped = execute(w, REQUEST_1, repo_sync(w));
    assert_eq!(stopped.code, ResultCode::RecoveryRequired);
    let Some(MutationDataDto::SynchronizationConflict(data)) = &stopped.data else {
        panic!("a synchronization conflict's data");
    };
    (
        OperationId::parse(&data.conflict.operation_id).unwrap(),
        data.conflict.next_action,
    )
}

/// A conflict on primary in `TICKET`'s canonical source, with all three
/// sides: its operation, the next step its synchronization gave, and the
/// local and incoming parents.
fn canonical_conflict(w: &World) -> (OperationId, ConflictNextAction, git2::Oid, git2::Oid) {
    let path = merging::ticket_path(TICKET);
    let (local, incoming) = diverge(
        w,
        &[file(&path, source("Base").as_bytes())],
        &[file(&path, source("Local").as_bytes())],
        &[file(&path, source("Incoming").as_bytes())],
    );
    let (operation, next) = stop(w);
    (operation, next, local, incoming)
}

/// A conflict on primary in `PLAIN`, which each side adds with other
/// bytes. Returns the operation and the two parents.
fn plain_conflict(w: &World) -> (OperationId, git2::Oid, git2::Oid) {
    let (local, incoming) = diverge(
        w,
        &[],
        &[file(PLAIN, b"local conflict\n")],
        &[file(PLAIN, b"incoming conflict\n")],
    );
    let (operation, next) = stop(w);
    assert_eq!(next, ConflictNextAction::ExternalRepair);
    (operation, local, incoming)
}

/// `TICKET`'s source, titled `title`.
fn source(title: &str) -> String {
    merging::ticket_source(TICKET, title)
}

/// `TICKET`'s source, titled `Base` and closed at `at`.
fn closed_source(at: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {TICKET}\ntitle: Base\n\
         type: task\nstatus: done\nclosed_at: {at}\nclosed_by: Fixture <fixture@example.invalid>\n\
         ---\nBody of Base.\n"
    )
}

/// `show_conflict` of `operation`, checked as every read is: the data
/// against its schema and in its envelope, and what it renders, but the
/// sides it was asked for, and what a failure renders, scanned for the
/// world's private material.
fn show(w: &World, operation: OperationId) -> Result<ConflictDto, ReadError> {
    let repo = w.service.resolve_repository(&w.root).unwrap();
    let result = w.service.show_conflict(&repo, operation);
    match &result {
        Ok(dto) => {
            let mut value = serde_json::to_value(dto).unwrap();
            assert!(schema::check_published(SCHEMA, &value).is_ok());
            let envelope = Envelope::read_success("conflict show", repo.scope(), dto.clone());
            let envelope = serde_json::to_value(envelope).unwrap();
            assert!(schema::check_published("envelope.schema.json", &envelope).is_ok());
            for path in value["paths"].as_array_mut().unwrap() {
                for side in ["base", "local", "incoming"] {
                    path[side] = Value::Null;
                }
            }
            assert!(ssh_privacy::clean(value.to_string().as_bytes(), &w.probes).is_ok());
        }
        Err(error) => {
            let rendered = format!("{error:?} {error}");
            assert!(ssh_privacy::clean(rendered.as_bytes(), &w.probes).is_ok());
        }
    }
    result
}

/// The inspection the library issues for `operation`'s live conflict.
fn inspect(w: &World, operation: OperationId) -> SynchronizationConflictInspection {
    w.service
        .inspect_synchronization_recovery(&w.root, operation)
        .unwrap()
}

/// A resolution of `operation`'s live conflict with `sources`, one per
/// path in the inspection's order, on `service`.
fn resolve_with(
    w: &World,
    service: &RepositoryService,
    operation: OperationId,
    sources: &[&[u8]],
) -> Result<ResolveSynchronizationOutcome, SynchronizationError> {
    let inspection = inspect(w, operation);
    assert_eq!(inspection.paths.len(), sources.len());
    service.resolve_synchronization(ResolveSynchronizationRequest::new(
        w.root.clone(),
        operation,
        OperationId::new(),
        inspection.observation.clone(),
        inspection
            .paths
            .iter()
            .zip(sources)
            .map(|(path, source)| {
                (
                    path.token.clone(),
                    RedactedConflictBytes::from_bytes(source.to_vec()),
                )
            })
            .collect(),
        None,
    ))
}

/// The canonical conflict resolved and checkpointed, as `conflict
/// resolve`'s library call leaves it: its operation, and the resolution
/// commit.
fn resolved_conflict(w: &World) -> (OperationId, git2::Oid) {
    let (operation, ..) = canonical_conflict(w);
    let resolved = source("Resolved");
    let Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid }) =
        resolve_with(w, &w.service, operation, &[resolved.as_bytes()])
    else {
        panic!("a resolution checkpoint");
    };
    (operation, commit_oid)
}

/// The parents of the resolution commit `commit`: the conflict's local
/// and incoming parents.
fn parents_of(w: &World, commit: git2::Oid) -> Vec<git2::Oid> {
    let repo = w.repo().unwrap();
    let merge = repo.find_commit(commit).unwrap();
    merge.parent_ids().collect()
}

/// A restart of `operation`, as `operation resume` makes one.
fn restart(w: &World, operation: OperationId) -> SynchronizeRemoteRequest {
    SynchronizeRemoteRequest {
        operation_id: operation,
        restart: true,
        ..w.primary()
    }
}

/// The phase of the integration step whose conflict `operation` met.
fn step_phase(w: &World, operation: OperationId) -> String {
    w.db()
        .unwrap()
        .query_row(
            "SELECT step.phase FROM remote_integration_steps step
               JOIN remote_operation_records operation ON operation.id = step.operation_record_id
              WHERE operation.operation_ulid = ?1 AND step.conflict_digest IS NOT NULL
              ORDER BY step.window_number DESC, step.ordinal DESC LIMIT 1",
            [operation.to_string()],
            |row| row.get(0),
        )
        .unwrap()
}

/// What every read of a synchronization of primary with no live conflict
/// holds: the state and next step it is given, and no observation, no
/// eligibility and no path.
fn settled(
    w: &World,
    operation: OperationId,
    local: git2::Oid,
    incoming: git2::Oid,
    state: ConflictState,
    next_action: ConflictReadNextAction,
) -> ConflictDto {
    ConflictDto {
        // The sides' base, whether or not a live inspection reads it.
        merge_base: w
            .repo()
            .unwrap()
            .merge_base(local, incoming)
            .ok()
            .map(|base| base.to_string()),
        operation_id: operation.to_string(),
        comment_operation_id: None,
        target: ConflictTarget::Primary,
        item_id: None,
        stage: ConflictStage::Primary,
        state,
        next_action,
        request_id: None,
        eligibility: None,
        local_parent: local.to_string(),
        incoming_parent: incoming.to_string(),
        observation: None,
        historical: false,
        paths: Vec::new(),
    }
}

/// Checks `dto` against its read golden under `tests/fixtures/read_v1`,
/// in the envelope `conflict show` gives it.
fn assert_read_golden(w: &World, name: &str, dto: &ConflictDto) {
    let repo = w.service.resolve_repository(&w.root).unwrap();
    let root = repo.scope().repository.unwrap();
    let mut placeholders = vec![
        (root.as_str(), "<repository>"),
        (dto.operation_id.as_str(), "<operation>"),
        (dto.local_parent.as_str(), "<local-parent>"),
        (dto.incoming_parent.as_str(), "<incoming-parent>"),
    ];
    if let Some(observation) = &dto.observation {
        placeholders.push((observation.as_str(), "<observation>"));
    }
    if let Some(base) = &dto.merge_base {
        placeholders.push((base.as_str(), "<merge-base>"));
    }
    for path in &dto.paths {
        placeholders.push((path.token.as_str(), "<token>"));
        for change in [&path.local_change, &path.incoming_change]
            .into_iter()
            .flatten()
        {
            placeholders.push((change.at.as_str(), "<time>"));
        }
    }
    golden::assert_contract(
        &golden::ContractCase {
            name,
            data_schema: Some(SCHEMA),
            placeholders: &placeholders,
            sentinels: &[],
        },
        &Envelope::read_success("conflict show", repo.scope(), dto.clone()),
    );
}

/// The operator's own tooling installs a whole committed merge: the
/// commit, the branch, and a worktree and index that match it
/// (`install_repair`). `cleanup` removes the merge metadata, as `git
/// commit` does.
fn install_repair(repo: &git2::Repository, repaired: git2::Oid, cleanup: bool) {
    repo.checkout_tree(
        &repo.find_object(repaired, None).unwrap(),
        Some(
            git2::build::CheckoutBuilder::new()
                .force()
                .remove_untracked(true),
        ),
    )
    .unwrap();
    repo.reference(MAIN, repaired, true, "external repair")
        .unwrap();
    let mut index = repo.index().unwrap();
    index
        .read_tree(&repo.find_commit(repaired).unwrap().tree().unwrap())
        .unwrap();
    index.write().unwrap();
    if cleanup {
        repo.cleanup_state().unwrap();
    }
}

/// Whether `text` holds a byte that is a control character.
#[cfg(not(windows))]
fn raw_control(text: &str) -> bool {
    text.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
}

/// An observer that cancels the synchronization at the first safe point
/// it is told of.
struct CancelAtFirst;

impl SynchronizationObserver for CancelAtFirst {
    fn safe_point(&mut self, _: RemoteOperationSafePoint) -> SafePointRequest {
        SafePointRequest::Cancel
    }
}

fn c4_conflict_read_canonical() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, next, local, incoming) = canonical_conflict(&w);
    let dto = show(&w, operation).unwrap();
    assert_eq!(dto.state, ConflictState::ConflictPending);
    assert_eq!(dto.next_action, ConflictReadNextAction::Resolve);
    // The read and the synchronization agree on the next step.
    assert_eq!(dto.next_action.as_str(), next.as_str());
    assert_eq!(dto.operation_id, operation.to_string());
    assert_eq!(dto.comment_operation_id, None);
    assert_eq!(dto.target, ConflictTarget::Primary);
    assert_eq!(dto.item_id, None);
    assert_eq!(dto.stage, ConflictStage::Primary);
    assert_eq!(dto.request_id, None);
    assert_eq!(
        dto.eligibility,
        Some(ConflictReadEligibility::EligibleCanonical)
    );
    assert_eq!(dto.local_parent, local.to_string());
    assert_eq!(dto.incoming_parent, incoming.to_string());
    assert!(!dto.historical);
    // The observation and the path's token are the strings R-9 derives
    // from the library's inspection.
    let inspection = inspect(&w, operation);
    let observation = repository::observation_text(&inspection.observation);
    assert_eq!(dto.observation.as_deref(), Some(observation.as_str()));
    assert!(observation.starts_with("conflict-v1:"));
    assert_eq!(observation.len(), "conflict-v1:".len() + 64);
    let tokens = repository::path_tokens(&inspection);
    assert_eq!(tokens.len(), 1);
    assert!(tokens[0].0.starts_with("conflict-path-v1:"));
    assert_eq!(tokens[0].0.len(), "conflict-path-v1:".len() + 64);
    // Each side's change is its own commit's: the fixture's author, and a
    // time in RFC 3339 UTC; the base is the commit both sides began from.
    let change = |side: &Option<ConflictSideChangeDto>| {
        let side = side.clone().expect("each side changed the path");
        assert_eq!(side.author, "Fixture <fixture@example.invalid>");
        assert!(side.at.ends_with('Z') && side.at.len() == 20, "{}", side.at);
        side
    };
    let merge_base = dto.merge_base.clone().expect("the sides share a base");
    assert_ne!(merge_base, dto.local_parent);
    assert_ne!(merge_base, dto.incoming_parent);
    let local_change = change(&dto.paths[0].local_change);
    let incoming_change = change(&dto.paths[0].incoming_change);
    assert_eq!(
        dto.paths,
        [ConflictPathDto {
            local_change: Some(local_change),
            incoming_change: Some(incoming_change),
            display_path: merging::ticket_path(TICKET),
            token: tokens[0].0.clone(),
            kind: ConflictPathKind::Ticket,
            structure: ConflictPathStructure::Regular,
            content_available: true,
            base: Some(source("Base")),
            local: Some(source("Local")),
            incoming: Some(source("Incoming")),
        }]
    );
    // The token resolves to the library's own, whose sides are the
    // read's.
    let sides = w
        .service
        .read_synchronization_conflict(&tokens[0].1)
        .unwrap();
    assert_eq!(
        sides.incoming.map(|side| side.bytes().to_vec()),
        Some(source("Incoming").into_bytes())
    );
    // Two reads of unchanged state are the same.
    assert_eq!(show(&w, operation).unwrap(), dto);
    assert_read_golden(&w, "conflict_show_conflict_pending", &dto);
    Ok(())
}

/// One side of `c4_conflict_read_noncanonical_or_structural`'s merge: the
/// ticket's source, a binary file and an executable script.
fn mixed_files<'a>(
    ticket: &'a str,
    (source, binary, script): &'a (String, Vec<u8>, Vec<u8>),
) -> Vec<File<'a>> {
    vec![
        file(ticket, source.as_bytes()),
        File {
            path: b"blob.bin",
            bytes: binary,
            mode: REGULAR,
        },
        File {
            path: b"tool.sh",
            bytes: script,
            mode: EXECUTABLE,
        },
        // The same script as a regular file: text, and no item.
        File {
            path: b"plain.sh",
            bytes: script,
            mode: REGULAR,
        },
    ]
}

fn c4_conflict_read_noncanonical_or_structural() -> Result<(), FixtureError> {
    let w = world()?;
    let ticket = merging::ticket_path(TICKET);
    let sides = ["Base", "Local", "Incoming"].map(|title| {
        let name = title.to_ascii_lowercase();
        (
            source(title),
            format!("\0{name}\0").into_bytes(),
            format!("echo {name}\n").into_bytes(),
        )
    });
    let [base, local, incoming] = sides.each_ref().map(|side| mixed_files(&ticket, side));
    diverge(&w, &base, &local, &incoming);
    let (operation, next) = stop(&w);
    let dto = show(&w, operation).unwrap();
    assert_eq!(dto.state, ConflictState::ConflictPending);
    assert_eq!(dto.next_action, ConflictReadNextAction::ExternalRepair);
    assert_eq!(dto.next_action.as_str(), next.as_str());
    assert_eq!(
        dto.eligibility,
        Some(ConflictReadEligibility::ExternalResolutionRequired)
    );
    assert!(dto.observation.is_some());
    assert!(!dto.historical);
    // Every path with its kind, in raw byte order; sides only for the
    // item's canonical text (R-10).
    let shape: Vec<_> = dto
        .paths
        .iter()
        .map(|path| {
            (
                path.display_path.as_str(),
                path.kind,
                path.structure,
                path.content_available,
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (
                ticket.as_str(),
                ConflictPathKind::Ticket,
                ConflictPathStructure::Regular,
                true
            ),
            (
                "blob.bin",
                ConflictPathKind::Noncanonical,
                ConflictPathStructure::Binary,
                false
            ),
            (
                "plain.sh",
                ConflictPathKind::Noncanonical,
                ConflictPathStructure::Binary,
                false
            ),
            (
                "tool.sh",
                ConflictPathKind::Noncanonical,
                ConflictPathStructure::Executable,
                false
            ),
        ]
    );
    assert_eq!(dto.paths[0].local, Some(source("Local")));
    for path in &dto.paths[1..] {
        assert!(path.base.is_none() && path.local.is_none() && path.incoming.is_none());
    }
    // The library would read the regular non-item file as text; the read
    // still gives it no sides.
    let tokens = repository::path_tokens(&inspect(&w, operation));
    let (_, plain) = tokens
        .iter()
        .find(|(text, _)| *text == dto.paths[2].token)
        .unwrap();
    let sides = w.service.read_synchronization_conflict(plain).unwrap();
    assert_eq!(
        sides.local.map(|side| side.bytes().to_vec()),
        Some(b"echo local\n".to_vec())
    );
    Ok(())
}

fn c4_conflict_read_incompatible_closures() -> Result<(), FixtureError> {
    let w = world()?;
    let path = merging::ticket_path(TICKET);
    let local = closed_source("2026-10-25T12:00:00Z");
    let incoming = closed_source("2026-10-26T12:00:00Z");
    diverge(
        &w,
        &[file(&path, source("Base").as_bytes())],
        &[file(&path, local.as_bytes())],
        &[file(&path, incoming.as_bytes())],
    );
    let (operation, next) = stop(&w);
    let dto = show(&w, operation).unwrap();
    assert_eq!(dto.state, ConflictState::ConflictPending);
    // The two closures cannot both stand: the set is repaired outside as
    // a whole (R-40).
    assert_eq!(dto.next_action, ConflictReadNextAction::ExternalRepair);
    assert_eq!(dto.next_action.as_str(), next.as_str());
    assert_eq!(
        dto.eligibility,
        Some(ConflictReadEligibility::ExternalResolutionRequired)
    );
    assert!(dto.observation.is_some());
    assert_eq!(dto.paths.len(), 1);
    assert_eq!(dto.paths[0].display_path, path);
    assert_eq!(dto.paths[0].kind, ConflictPathKind::Ticket);
    assert_eq!(
        dto.paths[0].structure,
        ConflictPathStructure::IncompatibleClosures
    );
    // An item's text, so its sides are given whatever its structure (R-10).
    assert!(dto.paths[0].content_available);
    assert_eq!(dto.paths[0].base, Some(source("Base")));
    assert_eq!(dto.paths[0].local.as_deref(), Some(local.as_str()));
    assert_eq!(dto.paths[0].incoming.as_deref(), Some(incoming.as_str()));
    // The library refuses to resolve the set, before any write (fact 33).
    let resolved = source("Resolved");
    assert!(matches!(
        resolve_with(&w, &w.service, operation, &[resolved.as_bytes()]),
        Err(SynchronizationError::ExternalResolutionRequired { .. })
    ));
    Ok(())
}

fn c4_conflict_read_markers_removed() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, ..) = canonical_conflict(&w);
    let before = show(&w, operation).unwrap();
    // The markers are removed in the worktree; the index's stages are
    // left as they were (fact 31).
    std::fs::write(
        w.root.join(merging::ticket_path(TICKET)),
        source("Resolved"),
    )
    .unwrap();
    let after = show(&w, operation).unwrap();
    assert_eq!(after.state, ConflictState::ConflictPending);
    assert_eq!(after.next_action, ConflictReadNextAction::Resolve);
    // The same observation, tokens and sides.
    assert_eq!(after, before);
    Ok(())
}

fn c4_conflict_read_resolution_prepared() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, ..) = canonical_conflict(&w);
    let before = show(&w, operation).unwrap();
    let failing = RepositoryService::open_at_with_failure_point_for_testing(
        &w.data(),
        FailurePoint::ResolutionAfterPathWrite,
    )
    .unwrap();
    let resolved = source("Resolved");
    // `conflict resolve` makes the attempt, which records its request
    // (R-35).
    let stopped = call(
        &w,
        &failing,
        REQUEST_2,
        Mutation::ConflictResolve(ConflictResolveInput {
            root: w.root.clone(),
            operation_id: operation,
            observation: before.observation.clone().unwrap(),
            resolutions: vec![ConflictResolutionInput {
                token: before.paths[0].token.clone(),
                source: resolved.clone(),
            }],
        }),
        Provider,
        &mut NoProgress,
        &CancellationToken::new(),
    );
    assert!(stopped.code.failure_class().is_some());
    assert_eq!(step_phase(&w, operation), "resolution_prepared");
    // The path holds what the attempt wrote.
    assert_eq!(
        std::fs::read_to_string(w.root.join(merging::ticket_path(TICKET))).unwrap(),
        resolved
    );
    let dto = show(&w, operation).unwrap();
    // Fact 86: the inspection still issues the observation, and the
    // recorded conflict's tokens and sides.
    assert!(dto.observation.is_some());
    assert_eq!(dto.observation, before.observation);
    assert_eq!(dto.paths, before.paths);
    assert_eq!(dto.state, ConflictState::ResolutionPrepared);
    assert_eq!(dto.next_action, ConflictReadNextAction::RetryResolution);
    assert!(dto.historical);
    assert_eq!(
        dto.eligibility,
        Some(ConflictReadEligibility::EligibleCanonical)
    );
    // The request whose attempt is unfinished (R-35).
    assert_eq!(dto.request_id.as_deref(), Some(REQUEST_2));
    Ok(())
}

fn c4_conflict_read_commit_prepared() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, _, local, incoming) = canonical_conflict(&w);
    let failing = RepositoryService::open_at_with_failure_point_for_testing(
        &w.data(),
        FailurePoint::ResolutionAfterCandidatePrepared,
    )
    .unwrap();
    let resolved = source("Resolved");
    let _ = resolve_with(&w, &failing, operation, &[resolved.as_bytes()]);
    assert_eq!(step_phase(&w, operation), "commit_prepared");
    // The ref has not moved.
    assert_eq!(w.repo().unwrap().refname_to_id(MAIN).unwrap(), local);
    assert_eq!(
        show(&w, operation).unwrap(),
        settled(
            &w,
            operation,
            local,
            incoming,
            ConflictState::ResolutionPrepared,
            ConflictReadNextAction::Resume
        )
    );
    Ok(())
}

fn c4_conflict_read_resolved() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, commit) = resolved_conflict(&w);
    assert_eq!(step_phase(&w, operation), "applied");
    let parents = parents_of(&w, commit);
    assert_eq!(
        show(&w, operation).unwrap(),
        settled(
            &w,
            operation,
            parents[0],
            parents[1],
            ConflictState::Resolved,
            ConflictReadNextAction::Resume
        )
    );
    Ok(())
}

fn c4_conflict_read_resolved_then_saved() -> Result<(), FixtureError> {
    let mut w = world()?;
    let context = w.context()?;
    assert_eq!(execute(&w, SETUP, item_sync(&w)).code, ResultCode::Ok);
    // Each side gives the item's ticket another title.
    let path = merging::ticket_path(ITEM);
    let local = commit_in(
        &context.worktree,
        CONTEXT,
        &path,
        merging::ticket_source(ITEM, "Local").as_bytes(),
    )?;
    merging::fetch_into_peer(&w, CONTEXT)?;
    let parent = w.peer.refname_to_id(CONTEXT).unwrap();
    let incoming = commit_path(
        &w.peer,
        parent,
        &path,
        merging::ticket_source(ITEM, "Incoming").as_bytes(),
    )?;
    w.peer
        .reference(CONTEXT, incoming, true, "fixture")
        .unwrap();
    push_peer(&w.peer, &w.server, CONTEXT)?;
    let stopped = execute(&w, REQUEST_1, item_sync(&w));
    let Some(MutationDataDto::SynchronizationConflict(data)) = &stopped.data else {
        panic!("a synchronization conflict's data");
    };
    let operation = OperationId::parse(&data.conflict.operation_id).unwrap();
    let resolved = merging::ticket_source(ITEM, "Resolved");
    assert!(matches!(
        resolve_with(&w, &w.service, operation, &[resolved.as_bytes()]),
        Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
    ));
    let expected = ConflictDto {
        target: ConflictTarget::Ticket,
        item_id: Some(ITEM.to_owned()),
        stage: ConflictStage::Context,
        ..settled(
            &w,
            operation,
            local,
            incoming,
            ConflictState::Resolved,
            ConflictReadNextAction::Resume,
        )
    };
    assert_eq!(show(&w, operation).unwrap(), expected);
    // A local save in the context, before the resolution is published.
    let tip = w.repo().unwrap().refname_to_id(CONTEXT).unwrap();
    let current = std::fs::read(context.worktree.join(&path)).unwrap();
    let saved = w
        .service
        .save_ticket(SaveTicketRequest {
            target: AuthoringTarget {
                root: w.root.clone(),
                kind: AuthoringKind::Ticket,
                item_id: ITEM.parse().unwrap(),
                intent: ContextIntent::Edit,
                operation_id: OperationId::new(),
            },
            draft: TicketDraft {
                title: "Saved".into(),
                body: "Saved after the resolution.\n".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
            },
            expected_path: ExpectedPathObservation::Blake3(*blake3::hash(&current).as_bytes()),
        })
        .unwrap();
    assert!(matches!(saved, SaveOutcome::Saved { .. }));
    let repo = w.repo().unwrap();
    let saved_tip = repo.refname_to_id(CONTEXT).unwrap();
    assert!(repo.graph_descendant_of(saved_tip, tip).unwrap());
    assert_eq!(show(&w, operation).unwrap(), expected);
    Ok(())
}

fn c4_conflict_read_repaired() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, local, incoming) = plain_conflict(&w);
    let repo = w.repo().unwrap();
    let repaired = commit_files(
        &repo,
        local,
        &[local, incoming],
        &[file(PLAIN, b"repaired conflict\n")],
    );
    // A whole committed merge, whose tool left the merge metadata.
    install_repair(&repo, repaired, false);
    assert!(repo.path().join("MERGE_HEAD").exists());
    let expected = settled(
        &w,
        operation,
        local,
        incoming,
        ConflictState::Repaired,
        ConflictReadNextAction::Resume,
    );
    let dto = show(&w, operation).unwrap();
    assert_eq!(dto, expected);
    assert_read_golden(&w, "conflict_show_repaired", &dto);
    // As `git commit` leaves it.
    repo.cleanup_state().unwrap();
    assert_eq!(show(&w, operation).unwrap(), expected);
    // The restart takes the repair up, as the read said it would.
    let published = w.sync(restart(&w, operation)).unwrap();
    outcome(published, true, SynchronizationTarget::Primary, repaired);
    assert_eq!(
        show(&w, operation).unwrap(),
        settled(
            &w,
            operation,
            local,
            incoming,
            ConflictState::Complete,
            ConflictReadNextAction::None
        )
    );
    Ok(())
}

fn c4_conflict_read_repair_refused() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, local, incoming) = plain_conflict(&w);
    let repo = w.repo().unwrap();
    let path = w.root.join(PLAIN);
    let index_file = repo.path().join("index");
    let marked = std::fs::read(&path).unwrap();
    let conflicted = std::fs::read(&index_file).unwrap();
    let pending = show(&w, operation).unwrap();
    assert_eq!(pending.state, ConflictState::ConflictPending);
    assert_eq!(pending.next_action, ConflictReadNextAction::ExternalRepair);
    let refused = settled(
        &w,
        operation,
        local,
        incoming,
        ConflictState::RepairRefused,
        ConflictReadNextAction::ExternalRepair,
    );
    let restart_refused = || {
        matches!(
            w.sync(restart(&w, operation)),
            Err(SynchronizationError::RecoveryRequired)
        )
    };
    // Staged without a commit.
    std::fs::write(&path, b"repaired conflict\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new(PLAIN)).unwrap();
    index.write().unwrap();
    assert_eq!(show(&w, operation).unwrap(), refused);
    assert!(restart_refused());
    // Undone, the conflict is pending again.
    std::fs::write(&index_file, &conflicted).unwrap();
    std::fs::write(&path, &marked).unwrap();
    assert_eq!(show(&w, operation).unwrap(), pending);
    // Committed with wrong parents: one parent, then reversed parents.
    for parents in [vec![local], vec![incoming, local]] {
        let wrong = commit_files(
            &repo,
            local,
            &parents,
            &[file(PLAIN, b"repaired conflict\n")],
        );
        install_repair(&repo, wrong, false);
        assert_eq!(show(&w, operation).unwrap(), refused);
        assert!(restart_refused());
        repo.reference(MAIN, local, true, "false repair undone")
            .unwrap();
        std::fs::write(&index_file, &conflicted).unwrap();
        std::fs::write(&path, &marked).unwrap();
    }
    assert_eq!(show(&w, operation).unwrap(), pending);
    Ok(())
}

/// A valid outside repair beside a stale Git lock: the restart refuses it
/// (`refuse_local_reconciliation_locks`), and so does the read.
fn c4_conflict_read_repair_beside_a_lock() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, local, incoming) = plain_conflict(&w);
    let repo = w.repo().unwrap();
    let repaired = commit_files(
        &repo,
        local,
        &[local, incoming],
        &[file(PLAIN, b"repaired conflict\n")],
    );
    install_repair(&repo, repaired, true);
    // A stale lock of the index, then of the branch. Every platform names
    // both files.
    for lock in [
        repo.path().join("index.lock"),
        repo.commondir().join("refs/heads/main.lock"),
    ] {
        std::fs::write(&lock, b"").unwrap();
        assert_eq!(
            show(&w, operation).unwrap_err().code(),
            ResultCode::RecoveryRequired
        );
        assert!(matches!(
            w.sync(restart(&w, operation)),
            Err(SynchronizationError::RecoveryRequired)
        ));
        std::fs::remove_file(&lock).unwrap();
    }
    // With the lock gone, the repair is read as one, and a restart takes
    // it up.
    assert_eq!(
        show(&w, operation).unwrap(),
        settled(
            &w,
            operation,
            local,
            incoming,
            ConflictState::Repaired,
            ConflictReadNextAction::Resume
        )
    );
    let published = w.sync(restart(&w, operation)).unwrap();
    outcome(published, true, SynchronizationTarget::Primary, repaired);
    Ok(())
}

/// An intact conflict whose configuration cannot be read: the inspection
/// cannot be made, so the read shows the recorded conflict as one to give up.
/// It never judges the conflict a refused repair.
fn c4_conflict_read_invalid_configuration() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, ..) = canonical_conflict(&w);
    let config = w.root.join(".manyhands/config.toml");
    let valid = std::fs::read(&config).unwrap();
    std::fs::write(&config, b"this is = = not a configuration\n").unwrap();
    assert!(w.repo().unwrap().index().unwrap().has_conflicts());
    let shown = show(&w, operation).unwrap();
    assert_eq!(shown.state, ConflictState::ConflictPending);
    assert_eq!(shown.next_action, ConflictReadNextAction::Abandon);
    // With the configuration restored, the same conflict is read.
    std::fs::write(&config, valid).unwrap();
    assert_eq!(
        show(&w, operation).unwrap().state,
        ConflictState::ConflictPending
    );
    Ok(())
}

fn c4_conflict_read_merge_aborted() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, local, incoming) = plain_conflict(&w);
    let repo = w.repo().unwrap();
    repo.reset(
        &repo.find_object(local, None).unwrap(),
        git2::ResetType::Hard,
        None,
    )
    .unwrap();
    repo.cleanup_state().unwrap();
    assert_eq!(repo.refname_to_id(MAIN).unwrap(), local);
    assert!(!repo.path().join("MERGE_HEAD").exists());
    assert!(!repo.index().unwrap().has_conflicts());
    assert_eq!(
        show(&w, operation).unwrap(),
        settled(
            &w,
            operation,
            local,
            incoming,
            ConflictState::RepairRefused,
            ConflictReadNextAction::ExternalRepair
        )
    );
    Ok(())
}

fn c4_conflict_read_cancelled() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, commit) = resolved_conflict(&w);
    let parents = parents_of(&w, commit);
    // The continuation's publication is cancelled.
    let continued = w.service.synchronize_remote_observed(
        restart(&w, operation),
        &mut SessionCredentials::new(Provider),
        SynchronizationSettings::default(),
        &mut CancelAtFirst,
    );
    assert!(matches!(continued, Err(SynchronizationError::Interrupted)));
    assert_eq!(phase(&w, operation)?, "cancelled");
    assert_eq!(
        show(&w, operation).unwrap(),
        settled(
            &w,
            operation,
            parents[0],
            parents[1],
            ConflictState::Cancelled,
            ConflictReadNextAction::Synchronize
        )
    );
    Ok(())
}

/// The one end-to-end check that the pieces of `conflict abandon` connect, over
/// a conflict a real synchronization installed: while it is pending every other
/// synchronization is `busy` and names it; the verb previews what it will put
/// back, gives the conflict up, and the repository is free; the item's own
/// divergence remains, so the next synchronization of the same target meets the
/// same conflict again.
fn c4_conflict_abandon_frees_the_repository_and_the_divergence_remains() -> Result<(), FixtureError>
{
    let w = world()?;
    let (operation, local, _incoming) = plain_conflict(&w);
    let input = || {
        Mutation::ConflictAbandon(ConflictAbandonInput {
            root: w.root.clone(),
            operation_id: operation,
        })
    };
    let run = |request: &str, confirmation, mutation| {
        w.service.execute(
            MutationCall {
                request_id: RequestId::parse(request).unwrap(),
                confirmation,
                mutation,
            },
            &mut SessionCredentials::new(Provider),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    };
    // Held: another synchronization is `busy`, and says which conflict holds
    // the repository and how to deal with it.
    let held = run(
        "01ARZ3NDEKTSV4RRFFQ69G5FZ1",
        None,
        Mutation::RepoSync(RepoSyncInput {
            root: w.root.clone(),
        }),
    );
    assert_eq!(held.code, ResultCode::Busy, "{held:?}");
    for kind in [
        RecoveryActionKind::ConflictShow,
        RecoveryActionKind::ConflictAbandon,
    ] {
        assert!(
            held.recovery.iter().any(|action| action.action == kind
                && action.operation_id.as_deref() == Some(&operation.to_string())),
            "{kind:?}: {:?}",
            held.recovery
        );
    }
    // The preview names the path the merge wrote and what will be put back.
    let prepared = w.service.prepare(&input());
    assert_eq!(prepared.code, ResultCode::Ok, "{prepared:?}");
    let preview = prepared
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .unwrap();
    let PreviewDetailsDto::ConflictAbandon(details) = &preview.details else {
        panic!("{:?}", preview.details)
    };
    assert_eq!(
        details
            .paths
            .iter()
            .map(|path| (path.path.as_str(), path.conflicted))
            .collect::<Vec<_>>(),
        vec![(PLAIN, true)]
    );
    assert!(details.worktree_restored);
    let root = w.root.canonicalize().unwrap();
    let confirmation_id = preview.confirmation_id.clone();
    let expires = preview.expires_at.clone();
    mutation_golden::assert_contract_at(
        "conflict_abandon_preview",
        root.to_str().unwrap(),
        Some("conflict_abandon_preview.schema.json"),
        &[
            (confirmation_id.as_str(), "<confirmation>"),
            (operation.to_string().as_str(), "<synchronization>"),
            (expires.as_str(), "<expires>"),
        ],
        &prepared,
    );
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let done = run("01ARZ3NDEKTSV4RRFFQ69G5FZ2", Some(confirmation), input());
    assert_eq!(done.code, ResultCode::Ok, "{done:?}");
    mutation_golden::assert_contract_at(
        "conflict_abandon",
        root.to_str().unwrap(),
        Some("operation_mutation.schema.json"),
        &[(operation.to_string().as_str(), "<synchronization>")],
        &done,
    );
    let repo = w.repo().unwrap();
    assert_eq!(repo.refname_to_id(MAIN).unwrap(), local);
    assert!(!repo.path().join("MERGE_HEAD").exists());
    assert!(!repo.index().unwrap().has_conflicts());
    assert!(repo.statuses(None).unwrap().is_empty());
    assert_eq!(phase(&w, operation)?, "cancelled");
    // Free: the repository is no longer held, and the same target meets the
    // same divergence, so the same conflict, again.
    let again = w.sync(w.primary());
    assert!(
        matches!(again, Err(SynchronizationError::ConflictPending { .. })),
        "{again:?}"
    );
    assert_ne!(
        w.db()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM remote_operation_records WHERE action='synchronize_primary'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        1,
        "a new synchronization began"
    );
    Ok(())
}

/// The row of `conflict abandon` in the conformance table: a primary conflict
/// a real synchronization left, given up under the request. Another actor
/// outdates the preview by taking the row up again (a new owner epoch).
pub(super) fn conforming_abandon(
    rule: &mut dyn FnMut(&conformance::Subject<'_>),
) -> Result<(), String> {
    use conformance::{Ask, NO_SUCH_CONFIRMATION, Recorded as Held, Subject};
    use std::cell::OnceCell;
    let w = world().map_err(|_| "a world with a server".to_owned())?;
    let (operation, ..) = plain_conflict(&w);
    let abandon = |operation_id| {
        Mutation::ConflictAbandon(ConflictAbandonInput {
            root: w.root.clone(),
            operation_id,
        })
    };
    let preview = OnceCell::new();
    let confirmation = || -> String {
        preview
            .get_or_init(|| {
                let prepared = w.service.prepare(&abandon(operation));
                assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
                prepared
                    .data
                    .as_ref()
                    .and_then(PrepareDataDto::preview)
                    .expect("a preview")
                    .confirmation_id
                    .clone()
            })
            .clone()
    };
    rule(&Subject {
        outdate: Some(&|| {
            confirmation();
            w.db()
                .expect("the database")
                .execute(
                    "UPDATE remote_operation_records SET owner_epoch=owner_epoch+1 WHERE operation_ulid=?1",
                    [operation.to_string()],
                )
                .expect("another owner takes the row up");
        }),
        call: &|id, ask| {
            let presented = match ask {
                Ask::Same | Ask::Changed => Some(confirmation()),
                Ask::Refused => Some(NO_SUCH_CONFIRMATION.to_owned()),
                Ask::Unconsented => None,
            };
            let mutation = match ask {
                // Another conflict: a changed input under a finished
                // request's ID.
                Ask::Changed => abandon(OperationId::new()),
                Ask::Same | Ask::Refused | Ask::Unconsented => abandon(operation),
            };
            let envelope = presenting(&w, id, presented.as_deref(), mutation);
            serde_json::to_vec(&envelope).expect("an envelope serializes")
        },
        record: &|id| {
            record(&w, id).map(|record| Held {
                finished: record.state == RequestState::Finished,
                image: format!("{record:?}"),
            })
        },
        request_rows: &|| {
            w.db()
                .expect("the database")
                .query_row("SELECT COUNT(*) FROM request_records", [], |row| row.get(0))
                .expect("the request records")
        },
    });
    Ok(())
}

/// The row of `conflict abandon`. The rows of the other commands of this
/// target are driven by their own cases.
fn c4_conflict_abandon_conformance() -> Result<(), FixtureError> {
    conformance_row("conflict abandon")
}

/// A comment whose publication met a conflict: giving the conflict up, by the
/// comment's operation, leaves the comment saved on the item's branch and the
/// worktree at its commit, and `operation list` shows no row that waits on the
/// conflict. The item's next `item sync` meets the divergence again.
fn c4_conflict_abandon_a_comment_stays_saved_and_nothing_stale_is_listed()
-> Result<(), FixtureError> {
    let mut w = world()?;
    let context = w.context()?;
    assert_eq!(execute(&w, SETUP, item_sync(&w)).code, ResultCode::Ok);
    let path = merging::ticket_path(ITEM);
    commit_in(
        &context.worktree,
        CONTEXT,
        &path,
        merging::ticket_source(ITEM, "Local").as_bytes(),
    )?;
    merging::fetch_into_peer(&w, CONTEXT)?;
    let parent = w.peer.refname_to_id(CONTEXT).unwrap();
    let incoming = commit_path(
        &w.peer,
        parent,
        &path,
        merging::ticket_source(ITEM, "Incoming").as_bytes(),
    )?;
    w.peer
        .reference(CONTEXT, incoming, true, "fixture")
        .unwrap();
    push_peer(&w.peer, &w.server, CONTEXT)?;
    let stopped = execute(
        &w,
        REQUEST_1,
        Mutation::CommentAdd(CommentAddInput {
            root: w.root.clone(),
            kind: AuthoringKind::Ticket,
            id: ITEM.parse().unwrap(),
            comment_id: COMMENT.parse().unwrap(),
            parent_id: None,
            body: "A comment on a conflicted item.\n".into(),
            created_by: None,
            metadata: Default::default(),
        }),
    );
    assert_eq!(stopped.code, ResultCode::RecoveryRequired);
    let comment = OperationId::parse(stopped.operation_id.as_deref().unwrap()).unwrap();
    let before = git2::Repository::open(&context.worktree)
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    let abandon = Mutation::ConflictAbandon(ConflictAbandonInput {
        root: w.root.clone(),
        operation_id: comment,
    });
    let prepared = w.service.prepare(&abandon);
    assert_eq!(prepared.code, ResultCode::Ok, "{prepared:?}");
    let preview = prepared
        .data
        .as_ref()
        .and_then(PrepareDataDto::preview)
        .unwrap();
    let PreviewDetailsDto::ConflictAbandon(details) = &preview.details else {
        panic!("{:?}", preview.details)
    };
    assert_eq!(details.comment_operation_id, Some(comment.to_string()));
    assert_eq!(details.item_id.as_deref(), Some(ITEM));
    assert_eq!(details.stage, "context");
    let confirmation = preview.confirmation_id.clone();
    let done = presenting(
        &w,
        "01ARZ3NDEKTSV4RRFFQ69G5FZ3",
        Some(&confirmation),
        abandon,
    );
    assert_eq!(done.code, ResultCode::Ok, "{done:?}");
    let repository = git2::Repository::open(&context.worktree).unwrap();
    assert_eq!(repository.head().unwrap().target(), Some(before));
    assert!(!repository.index().unwrap().has_conflicts());
    assert!(repository.statuses(None).unwrap().is_empty());
    // The comment is still saved on the item's branch.
    let listed = w
        .service
        .list_operations(&w.service.resolve_repository(&w.root).unwrap())
        .unwrap();
    assert!(
        listed
            .items
            .iter()
            .all(|row| row.failure_code
                != Some(crate::results::OperationFailureCode::ConflictPending)),
        "{listed:?}"
    );
    let stale: Vec<_> = listed
        .items
        .iter()
        .filter(|row| row.item_id.as_deref() == Some(ITEM))
        .map(|row| (row.operation_id.clone(), row.state.clone(), row.next_action))
        .collect();
    assert!(stale.is_empty(), "stale rows: {stale:?}");
    // The item's next sync meets the divergence again.
    let again = execute(&w, REQUEST_2, item_sync(&w));
    assert_eq!(again.code, ResultCode::RecoveryRequired, "{again:?}");
    Ok(())
}

fn c4_conflict_read_complete() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, commit) = resolved_conflict(&w);
    let published = w.sync(restart(&w, operation)).unwrap();
    outcome(published, true, SynchronizationTarget::Primary, commit);
    let parents = parents_of(&w, commit);
    let dto = show(&w, operation).unwrap();
    assert_eq!(
        dto,
        settled(
            &w,
            operation,
            parents[0],
            parents[1],
            ConflictState::Complete,
            ConflictReadNextAction::None
        )
    );
    assert_read_golden(&w, "conflict_show_complete", &dto);
    Ok(())
}

fn c4_conflict_read_busy() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, ..) = canonical_conflict(&w);
    let held = RepositoryService::hold_lease_for_testing(&w.root, &w.data(), LeaseKind::Repository)
        .unwrap();
    assert_eq!(show(&w, operation).unwrap_err().code(), ResultCode::Busy);
    drop(held);
    assert_eq!(
        show(&w, operation).unwrap().state,
        ConflictState::ConflictPending
    );
    Ok(())
}

fn c4_conflict_read_unknown_operation() -> Result<(), FixtureError> {
    let w = world()?;
    canonical_conflict(&w);
    assert_eq!(
        show(&w, OperationId::new()).unwrap_err().code(),
        ResultCode::OperationNotFound
    );
    Ok(())
}

fn c4_conflict_read_not_a_synchronization() -> Result<(), FixtureError> {
    let w = world()?;
    let created = execute(&w, REQUEST_2, create_other(&w));
    assert_eq!(created.code, ResultCode::Ok);
    let operation = OperationId::parse(created.operation_id.as_deref().unwrap()).unwrap();
    assert_eq!(
        show(&w, operation).unwrap_err().code(),
        ResultCode::InvalidInput
    );
    Ok(())
}

fn c4_conflict_read_local_sync() -> Result<(), FixtureError> {
    let w = world()?;
    let operation = leave_local_sync_conflict(&w);
    // Decision 19: found among the gate's records first, so never
    // `operation_not_found`.
    assert_eq!(
        show(&w, operation).unwrap_err().code(),
        ResultCode::InvalidInput
    );
    Ok(())
}

fn c4_conflict_read_comment_operation() -> Result<(), FixtureError> {
    let mut w = world()?;
    let context = w.context()?;
    assert_eq!(execute(&w, SETUP, item_sync(&w)).code, ResultCode::Ok);
    let path = merging::ticket_path(ITEM);
    commit_in(
        &context.worktree,
        CONTEXT,
        &path,
        merging::ticket_source(ITEM, "Local").as_bytes(),
    )?;
    merging::fetch_into_peer(&w, CONTEXT)?;
    let parent = w.peer.refname_to_id(CONTEXT).unwrap();
    let incoming = commit_path(
        &w.peer,
        parent,
        &path,
        merging::ticket_source(ITEM, "Incoming").as_bytes(),
    )?;
    w.peer
        .reference(CONTEXT, incoming, true, "fixture")
        .unwrap();
    push_peer(&w.peer, &w.server, CONTEXT)?;
    let stopped = execute(
        &w,
        REQUEST_1,
        Mutation::CommentAdd(CommentAddInput {
            root: w.root.clone(),
            kind: AuthoringKind::Ticket,
            id: ITEM.parse().unwrap(),
            comment_id: COMMENT.parse().unwrap(),
            parent_id: None,
            body: "A comment on a conflicted item.\n".into(),
            created_by: None,
            metadata: Default::default(),
        }),
    );
    assert_eq!(stopped.code, ResultCode::RecoveryRequired);
    let Some(MutationDataDto::Comment(data)) = &stopped.data else {
        panic!("a comment's data");
    };
    let comment = OperationId::parse(stopped.operation_id.as_deref().unwrap()).unwrap();
    let synchronization = OperationId::parse(&data.synchronization_id).unwrap();
    assert_ne!(comment, synchronization);
    // The comment's operation names its synchronization's conflict (R-5).
    let by_comment = show(&w, comment).unwrap();
    assert_eq!(by_comment.operation_id, synchronization.to_string());
    assert_eq!(by_comment.comment_operation_id, Some(comment.to_string()));
    assert_eq!(by_comment.state, ConflictState::ConflictPending);
    assert_eq!(by_comment.next_action, ConflictReadNextAction::Resolve);
    assert_eq!(
        Some(by_comment.next_action.as_str()),
        data.conflict
            .as_ref()
            .map(|conflict| conflict.next_action.as_str())
    );
    assert_eq!(by_comment.target, ConflictTarget::Ticket);
    assert_eq!(by_comment.item_id.as_deref(), Some(ITEM));
    assert_eq!(by_comment.stage, ConflictStage::Context);
    assert_eq!(by_comment.paths.len(), 1);
    // The synchronization's own ID reads the same.
    assert_eq!(show(&w, synchronization).unwrap(), by_comment);
    Ok(())
}

/// Folds the registry's write-ahead log into its file, so that the
/// file's bytes are every committed write.
fn checkpoint(w: &World) {
    let busy: i64 = w
        .db()
        .unwrap()
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
        .unwrap();
    assert_eq!(busy, 0);
}

fn c4_conflict_read_writes_nothing() -> Result<(), FixtureError> {
    let w = world()?;
    let (operation, _, local, _) = canonical_conflict(&w);
    let registry = w.data().join(REGISTRY_FILE);
    checkpoint(&w);
    let before = std::fs::read(&registry).unwrap();
    // A live conflict, read with its sides; then the same operation
    // asked for under an unknown ID and while the lease is held.
    assert_eq!(
        show(&w, operation).unwrap().state,
        ConflictState::ConflictPending
    );
    assert_eq!(
        show(&w, OperationId::new()).unwrap_err().code(),
        ResultCode::OperationNotFound
    );
    let held = RepositoryService::hold_lease_for_testing(&w.root, &w.data(), LeaseKind::Repository)
        .unwrap();
    assert_eq!(show(&w, operation).unwrap_err().code(), ResultCode::Busy);
    drop(held);
    // The merge aborted outside: a read that judges the repair, under the
    // lease, and refuses it.
    let repo = w.repo().unwrap();
    repo.reset(
        &repo.find_object(local, None).unwrap(),
        git2::ResetType::Hard,
        None,
    )
    .unwrap();
    repo.cleanup_state().unwrap();
    assert_eq!(
        show(&w, operation).unwrap().state,
        ConflictState::RepairRefused
    );
    checkpoint(&w);
    assert!(std::fs::read(&registry).unwrap() == before);
    Ok(())
}

#[cfg(not(windows))]
fn c4_conflict_read_hostile_path() -> Result<(), FixtureError> {
    let w = world()?;
    diverge(
        &w,
        &[raw_file(HOSTILE_PATH, b"base\n")],
        &[raw_file(HOSTILE_PATH, b"local\n")],
        &[raw_file(HOSTILE_PATH, b"incoming\n")],
    );
    let (operation, next) = stop(&w);
    let dto = show(&w, operation).unwrap();
    assert_eq!(dto.next_action.as_str(), next.as_str());
    assert_eq!(dto.paths.len(), 1);
    let path = &dto.paths[0];
    // Escaped once, by R-11's rule: no control byte is left in it.
    assert_eq!(path.display_path, "hostile-\\x1b[31mred\\x0aline.txt");
    assert!(!raw_control(&path.display_path));
    assert_eq!(path.kind, ConflictPathKind::Noncanonical);
    // It is text, but no item's: the read gives no sides (R-10).
    assert!(!path.content_available);
    assert!(path.base.is_none() && path.local.is_none() && path.incoming.is_none());
    // Neither rendering of the read holds a raw control byte.
    assert!(!raw_control(&format!("{dto:?}")));
    assert!(!raw_control(&serde_json::to_string(&dto).unwrap()));
    // Its token resolves to the library's own, whose side read the
    // library answers directly.
    let inspection = inspect(&w, operation);
    let tokens = repository::path_tokens(&inspection);
    let (_, token) = tokens.iter().find(|(text, _)| *text == path.token).unwrap();
    assert_eq!(token.clone(), inspection.paths[0].token);
    let sides = w.service.read_synchronization_conflict(token).unwrap();
    assert_eq!(
        sides.incoming.map(|side| side.bytes().to_vec()),
        Some(b"incoming\n".to_vec())
    );
    // Nor does a diagnostic of a read of it.
    let held = RepositoryService::hold_lease_for_testing(&w.root, &w.data(), LeaseKind::Repository)
        .unwrap();
    let error = show(&w, operation).unwrap_err();
    drop(held);
    assert_eq!(error.code(), ResultCode::Busy);
    assert!(!raw_control(&format!("{error} {error:?}")));
    Ok(())
}

#[cfg(target_os = "linux")]
fn c4_conflict_read_display_path() -> Result<(), FixtureError> {
    // R-11, byte for byte.
    assert_eq!(repository::conflict_display_path(DISPLAY_PATH), DISPLAYED);
    assert_eq!(
        repository::conflict_display_path(b" printable~ASCII/kept.md"),
        " printable~ASCII/kept.md"
    );
    assert_eq!(repository::conflict_display_path(b"\x7f\x1f"), "\\x7f\\x1f");
    // The same in a read.
    let w = world()?;
    diverge(
        &w,
        &[raw_file(DISPLAY_PATH, b"base\n")],
        &[raw_file(DISPLAY_PATH, b"local\n")],
        &[raw_file(DISPLAY_PATH, b"incoming\n")],
    );
    let (operation, _) = stop(&w);
    let dto = show(&w, operation).unwrap();
    assert_eq!(dto.paths.len(), 1);
    assert_eq!(dto.paths[0].display_path.as_bytes(), DISPLAYED.as_bytes());
    // A path that is no UTF-8 is never read for its sides (fact 32).
    assert!(!dto.paths[0].content_available);
    assert_eq!(dto.paths[0].kind, ConflictPathKind::Noncanonical);
    Ok(())
}
