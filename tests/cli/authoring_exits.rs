//! C3 exit, input, human-mode, privacy and documented-example evidence.
use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    time::{Duration, Instant},
};

use manyhands::repository::LeaseKind;
use serde_json::{Value, json};

use super::{
    index::Fixture,
    mutation::{REQUEST, checked, run},
};
use crate::support::{self, cli, items};

const AUDIT: &str = include_str!("../../docs/research/wave-03-api-audit.md");
const CLI_ONLY: &[&str] = &[
    "usage_error",
    "invalid_input",
    "invalid_id",
    "invalid_path",
    "cancelled",
    "internal_error",
];
const PART_A: &[&str] = &[
    "index refresh",
    "index rebuild",
    "folder create",
    "document create",
    "document save",
    "document move",
];
const TICKETS: &[&str] = &["ticket create", "ticket save", "ticket slug-assign"];
const REPAIRS: &[&str] = &["document repair", "ticket repair"];

enum How {
    Binary(&'static str),
    ActorThenBinary {
        case: &'static str,
        reason: &'static str,
    },
    Source(&'static str),
}

struct Row {
    code: &'static str,
    exit: i32,
    how: How,
}

macro_rules! row {
    ($code:literal, $exit:literal, $case:literal) => {
        Row {
            code: $code,
            exit: $exit,
            how: How::Binary($case),
        }
    };
}

// These are references to real-binary assertions, not synthetic envelopes.
// Shared fixture tests may provide more than one code; each code appears once.
const ROWS: &[Row] = &[
    #[cfg(unix)]
    row!(
        "cancelled",
        130,
        "interactive_consent_reads_the_source_from_stdin_and_the_answer_from_the_terminal"
    ),
    row!(
        "confirmation_required",
        3,
        "without_a_terminal_a_repair_needs_a_confirmation"
    ),
    row!(
        "confirmation_not_found",
        3,
        "a_confirmation_presented_after_cache_loss_is_confirmation_not_found"
    ),
    row!(
        "confirmation_mismatch",
        2,
        "repair_confirmations_refuse_changed_input_and_another_request"
    ),
    row!(
        "confirmation_used",
        3,
        "repair_confirmations_refuse_changed_input_and_another_request"
    ),
    row!(
        "identity_ambiguous",
        3,
        "an_id_another_item_holds_is_identity_ambiguous_and_makes_no_context"
    ),
    row!(
        "not_repairable",
        2,
        "a_path_with_no_nonconforming_entry_is_refused"
    ),
    row!(
        "path_not_found",
        2,
        "a_path_with_no_nonconforming_entry_is_refused"
    ),
    // A gated verb meets a pending first-time setup (Wave 06 Cycle 02): the
    // binary's `ticket create` is refused while the setup is recorded.
    row!(
        "setup_pending",
        3,
        "a_pull_request_enable_without_a_key_stops_with_no_selected_key"
    ),
    row!("ok", 0, "document_create_commits_one_checkpoint_offline"),
    row!(
        "already_applied",
        0,
        "a_save_that_omits_every_field_is_a_noop_for_a_library_written_document"
    ),
    row!(
        "usage_error",
        2,
        "index_verbs_need_a_request_id_without_a_terminal"
    ),
    row!(
        "invalid_input",
        2,
        "folder_create_refuses_bad_input_without_echoing_values"
    ),
    row!(
        "invalid_id",
        2,
        "document_inputs_are_closed_typed_and_private_and_bad_ids_keep_request_id"
    ),
    row!(
        "invalid_path",
        2,
        "a_move_to_an_escaping_destination_is_refused"
    ),
    row!("occupied_path", 2, "a_move_onto_a_file_is_occupied_path"),
    row!(
        "item_not_found",
        2,
        "a_document_save_of_a_ticket_id_is_item_not_found_with_its_scope"
    ),
    row!("not_confirmable", 2, "c3_confirmed_flags_match_prepare"),
    row!(
        "request_mismatch",
        2,
        "a_retry_after_another_actor_changed_an_omitted_field_is_request_mismatch"
    ),
    row!(
        "repository_not_enabled",
        2,
        "a_never_enabled_root_answers_by_whether_a_field_is_omitted"
    ),
    row!(
        "repository_not_registered",
        3,
        "a_lost_cache_answers_by_whether_a_field_is_omitted"
    ),
    row!(
        "index_unavailable",
        3,
        "index_refresh_on_a_corrupt_database_is_index_unavailable"
    ),
    row!(
        "external_change",
        3,
        "a_title_change_by_another_actor_makes_a_body_only_save_external_change"
    ),
    row!(
        "recovery_required",
        3,
        "interrupted_saves_follow_the_required_outcomes"
    ),
    row!("busy", 5, "busy_is_reached_with_the_lease_held"),
    row!(
        "internal_error",
        1,
        "an_unopenable_data_directory_is_internal_error"
    ),
    row!(
        "bare_repository",
        2,
        "document_create_root_refusals_reach_the_binary"
    ),
    row!(
        "not_repository",
        2,
        "document_create_root_refusals_reach_the_binary"
    ),
    row!(
        "not_repository_root",
        2,
        "document_create_root_refusals_reach_the_binary"
    ),
    row!(
        "repository_inaccessible",
        3,
        "document_create_root_refusals_reach_the_binary"
    ),
    row!(
        "invalid_configuration",
        3,
        "document_create_authoring_refusals_reach_the_binary"
    ),
    row!(
        "worktree_not_clean",
        3,
        "document_create_authoring_refusals_reach_the_binary"
    ),
    row!(
        "wrong_branch",
        3,
        "document_create_authoring_refusals_reach_the_binary"
    ),
    row!(
        "identity_required",
        3,
        "document_create_without_identity_reaches_the_binary"
    ),
    row!(
        "initials_required",
        3,
        "a_create_without_initials_is_initials_required_and_the_same_request_succeeds_with_initials"
    ),
    row!(
        "invalid_slug_configuration",
        3,
        "ticket_creation_with_bad_slug_configuration_is_refused_without_a_context"
    ),
    row!(
        "invalid_relationship",
        2,
        "ticket_inputs_are_closed_typed_and_private_and_relationship_text_is_library_validated"
    ),
    row!(
        "relationship_cycle",
        2,
        "ticket_create_refuses_a_dependency_cycle_and_a_parent_cycle_before_any_context_exists"
    ),
    row!(
        "slug_already_assigned",
        2,
        "slug_assign_on_a_ticket_with_another_code_is_slug_already_assigned"
    ),
    row!(
        "ticket_closed",
        3,
        "a_lifecycle_closed_ticket_refuses_save_and_slug_assign"
    ),
];

const REASONS: &[Row] = &[
    Row {
        code: "discovery_pending",
        exit: 4,
        how: How::ActorThenBinary {
            case: "commit_success_refresh_failure_is_completed_by_the_same_request",
            reason: "Owner decision 6: BeforeIndexTransactionCommit is a library-only failure seam. The actor proves partial/Incomplete with a committed checkpoint; the CLI completes the same request. This is not a binary exit-4 claim (src/results.rs:273–288; tests/cli/documents.rs).",
        },
    },
    Row {
        code: "registration_pending",
        exit: 4,
        how: How::Source(
            "Folder creation's pre-directory stale mark needs an injected registration failure, unavailable in the CLI child: src/repository/bridges/folder.rs:504–520 and src/repository.rs:10780–10818. Ordinary saves instead report discovery_pending.",
        ),
    },
    #[cfg(not(unix))]
    Row {
        code: "cancelled",
        exit: 130,
        how: How::Source(
            "Repair consent is exercised through the Unix-only PTY test interactive_consent_reads_the_source_from_stdin_and_the_answer_from_the_terminal. Windows consent remains the planned native manual check; C3 has no post-acceptance safe point.",
        ),
    },
    Row {
        code: "confirmation_expired",
        exit: 3,
        how: How::Source(
            "Repair consent expires after ten minutes; src/repository/mutation/confirm.rs:393–428. The clock seam is library-only; isolated CLI fixtures cannot advance it. No synthetic binary expiry is claimed.",
        ),
    },
];

fn set<'a>(values: impl IntoIterator<Item = &'a str>) -> BTreeSet<&'a str> {
    values.into_iter().collect()
}

fn assert_case_exists(case: &str) {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cli");
    let function = format!("#[test]\nfn {case}(");
    assert!(
        fs::read_dir(directory).unwrap().any(|entry| {
            let path = entry.unwrap().path();
            path.extension().is_some_and(|ext| ext == "rs")
                && fs::read_to_string(path).unwrap().contains(&function)
        }),
        "missing CLI test {case}"
    );
}

#[test]
fn the_c3_table_and_reasons_account_for_every_code_of_the_audit() {
    let section = AUDIT.split("#### C3 exit-coverage union").nth(1).unwrap();
    let published = section
        .split("```text\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let library = set(published.split_whitespace());
    assert_eq!(library.len(), 41);
    let expected = set(library.into_iter().chain(CLI_ONLY.iter().copied()));
    assert_eq!(expected.len(), 43);
    let covered = set(ROWS.iter().map(|r| r.code));
    let reasons = set(REASONS.iter().map(|r| r.code));
    assert_eq!(covered.len(), ROWS.len());
    assert_eq!(reasons.len(), REASONS.len());
    assert!(covered.is_disjoint(&reasons));
    assert_eq!(set(covered.into_iter().chain(reasons)), expected);
}

#[test]
fn every_c3_reference_names_an_existing_case() {
    for row in ROWS {
        let How::Binary(case) = row.how else {
            panic!("a row must be binary evidence")
        };
        assert_case_exists(case);
    }
    for row in REASONS {
        match row.how {
            How::ActorThenBinary { case, reason } => {
                assert_case_exists(case);
                assert!(!reason.is_empty());
            }
            How::Source(reason) => assert!(!reason.is_empty()),
            How::Binary(_) => panic!("binary evidence belongs in ROWS"),
        }
    }
}

#[test]
fn every_c3_exit_class_is_covered() {
    let binary: BTreeSet<_> = ROWS
        .iter()
        .filter(|row| matches!(row.how, How::Binary(_)))
        .map(|r| r.exit)
        .collect();
    for exit in [0, 2, 3, 5] {
        assert!(binary.contains(&exit), "missing binary exit {exit}");
    }
    assert!(ROWS.iter().chain(REASONS).any(|r| r.exit == 1));
    assert!(REASONS.iter().any(|r| r.exit == 4
        && matches!(
            r.how,
            How::ActorThenBinary {
                case: "commit_success_refresh_failure_is_completed_by_the_same_request",
                ..
            }
        )));
    #[cfg(unix)]
    assert!(binary.contains(&130));
    #[cfg(not(unix))]
    assert!(
        REASONS
            .iter()
            .any(|r| r.code == "cancelled" && r.exit == 130 && matches!(r.how, How::Source(_)))
    );
    // Fact 19 adds actor-only internal_error/partial evidence mapping to 4.
    // The internal_error row remains the genuine startup binary exit 1.
    assert_case_exists("a_repair_interrupted_after_its_write_is_completed_by_the_same_request");
    let all: BTreeSet<_> = ROWS.iter().chain(REASONS).map(|r| r.exit).collect();
    assert_eq!(all, [0, 1, 2, 3, 4, 5, 130].into_iter().collect());
}

fn show(f: &Fixture) -> Value {
    f.checked(
        "document",
        "show",
        &["--id", items::DOCUMENT_A],
        &[],
        0,
        "ok",
    )["data"]
        .clone()
}

#[test]
fn index_refresh_on_a_corrupt_database_is_index_unavailable() {
    let f = Fixture::new();
    let before = support::repository_and_worktree_snapshot(&f.repo);
    let refs = f.refs("refs/");
    // Fixture::new drops its service. Remove WAL/SHM before replacing the whole
    // database, preserving the approved corruption boundary (not partial damage).
    for name in ["manyhands.sqlite3-wal", "manyhands.sqlite3-shm"] {
        match fs::remove_file(f.data.path().join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => panic!("remove SQLite sidecar: {error}"),
        }
    }
    fs::write(f.data.path().join("manyhands.sqlite3"), [0xA5; 4096]).unwrap();
    let value = f.checked(
        "index",
        "refresh",
        &["--request-id", REQUEST],
        &[],
        3,
        "index_unavailable",
    );
    assert_eq!(value["command"], "index refresh");
    assert_eq!(value["request_id"], REQUEST);
    assert!(
        value["recovery"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| { action["action"] == "index.rebuild" })
    );
    assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
    assert_eq!(f.refs("refs/"), refs);
}

#[test]
fn busy_is_reached_with_the_lease_held() {
    let f = Fixture::new();
    let item = show(&f);
    // Full draft avoids a fill-read refusal before mutate::run's retry loop.
    let input = serde_json::to_vec(&json!({
        "observation": item["observation"], "title": item["title"], "body": "new body\n",
    }))
    .unwrap();
    let before = support::repository_and_worktree_snapshot(&f.repo);
    let _holder = support::hold_lease_in_child_for_test(
        &f.repo.root,
        &f.env.data,
        LeaseKind::Repository,
        "index_lease_child",
    );
    let start = Instant::now();
    let value = f.checked(
        "document",
        "save",
        &[
            "--id",
            items::DOCUMENT_A,
            "--request-id",
            REQUEST,
            "--input",
            "-",
        ],
        &input,
        5,
        "busy",
    );
    assert!(
        start.elapsed() >= Duration::from_millis(700),
        "bounded retry delays must run"
    );
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "lease holder deadline"
    );
    assert_eq!(value["request_id"], REQUEST);
    assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
}

fn available_c3_mutations() -> Vec<String> {
    let data = tempfile::tempdir().unwrap();
    let env = cli::CliEnv::new(data.path().join("data"));
    let help = checked(&["--help", "--json"], &env, &[], 0, "ok", None);
    help["data"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["available"] == true && c["delivered_by"] == "C3")
        .filter(|c| {
            c["options"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["name"] == "--request-id")
        })
        .map(|c| c["command"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn c3_confirmed_flags_match_prepare() {
    let commands = available_c3_mutations();
    assert_eq!(
        set(commands.iter().map(String::as_str)),
        set(PART_A.iter().chain(TICKETS).chain(REPAIRS).copied())
    );
    for command in commands {
        if REPAIRS.contains(&command.as_str()) {
            let f = super::repair::Fixture::new();
            let (resource, _) = command.split_once(' ').unwrap();
            let input = f.example(resource);
            let before = support::repository_and_worktree_snapshot(&f.shelf.fixture);
            let value = f.prepare(resource, &input);
            assert_eq!(value["command"], command);
            assert_eq!(value["data"]["details"]["adoption"], true);
            assert!(value["data"]["confirmation_id"].is_string());
            assert_eq!(
                support::repository_and_worktree_snapshot(&f.shelf.fixture),
                before
            );
            assert!(f.shelf.contexts().is_empty());
            continue;
        }
        let f = Fixture::new();
        let (resource, verb) = command.split_once(' ').unwrap();
        let mut extra = vec!["--prepare"];
        let input = match command.as_str() {
            "index refresh" | "index rebuild" => None,
            "folder create" => Some(json!({"path":"docs/new-folder"})),
            "document create" => Some(
                serde_json::from_slice::<Value>(include_bytes!(
                    "../fixtures/cli_input_v1/document_create.json"
                ))
                .unwrap(),
            ),
            "document save" => {
                extra.extend(["--id", items::DOCUMENT_A]);
                Some(json!({"observation":show(&f)["observation"],"body":"prepared body\n"}))
            }
            "document move" => {
                extra.extend(["--id", items::DOCUMENT_A]);
                let destination = f.checked(
                    "path",
                    "observe",
                    &["--path", "docs/moved.md"],
                    &[],
                    0,
                    "ok",
                );
                Some(
                    json!({"observation":show(&f)["observation"],"destination_path":"docs/moved.md","destination_observation":destination["data"]["observation"]}),
                )
            }
            "ticket create" => Some(
                serde_json::from_slice::<Value>(include_bytes!(
                    "../fixtures/cli_input_v1/ticket_create.json"
                ))
                .unwrap(),
            ),
            "ticket save" | "ticket slug-assign" => {
                extra.extend(["--id", items::TICKET_A]);
                let item = f.checked("ticket", "show", &["--id", items::TICKET_A], &[], 0, "ok");
                Some(json!({"observation":item["data"]["observation"]}))
            }
            _ => panic!("unaccounted mutation {command}"),
        };
        let bytes = input
            .map(|input| {
                extra.extend(["--input", "-"]);
                serde_json::to_vec(&input).unwrap()
            })
            .unwrap_or_default();
        let before = support::repository_and_worktree_snapshot(&f.repo);
        let value = f.checked(resource, verb, &extra, &bytes, 2, "not_confirmable");
        assert_eq!(value["command"], command);
        assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
    }
}

const NOOPS: &[(&str, How)] = &[
    (
        "document repair",
        How::Binary("each_repair_has_a_fresh_request_noop_with_its_own_confirmation"),
    ),
    (
        "ticket repair",
        How::Binary("each_repair_has_a_fresh_request_noop_with_its_own_confirmation"),
    ),
    (
        "ticket create",
        How::Binary("ticket_verbs_have_human_success_refusal_and_fresh_noop_output"),
    ),
    (
        "ticket save",
        How::Binary("a_ticket_save_omitting_every_field_is_a_committed_library_written_noop"),
    ),
    (
        "ticket slug-assign",
        How::Binary("slug_assign_adds_a_code_and_is_a_noop_when_repeated"),
    ),
    (
        "folder create",
        How::Binary("folder_create_of_an_existing_folder_is_a_noop"),
    ),
    (
        "document create",
        How::Binary("document_verbs_have_human_success_refusal_and_noop_output"),
    ),
    (
        "document save",
        How::Binary("a_save_that_omits_every_field_is_a_noop_for_a_library_written_document"),
    ),
    (
        "document move",
        How::Binary("a_move_to_its_own_path_is_a_noop"),
    ),
    (
        "index refresh",
        How::Source(
            "src/repository/mutation/bind/index.rs:80–88,133–159: each fresh request explicitly refreshes; successful completion and finished replay are ok, not already_applied/noop.",
        ),
    ),
    (
        "index rebuild",
        How::Source(
            "src/repository/mutation/bind/index.rs:80–88,148–159,263–270: each fresh request explicitly rebuilds; an unchanged canonical tree does not make index work a noop.",
        ),
    ),
];

#[test]
fn c3_noop_inventory_accounts_for_all_eleven_mutations() {
    let commands = available_c3_mutations();
    let available = set(commands.iter().map(String::as_str));
    assert_eq!(
        available,
        set(PART_A.iter().chain(TICKETS).chain(REPAIRS).copied())
    );
    assert_eq!(available, set(NOOPS.iter().map(|(verb, _)| *verb)));
    assert_eq!(NOOPS.len(), 11);
    let capability = AUDIT
        .split("#### C3 no-op capability")
        .nth(1)
        .unwrap()
        .split("#### ")
        .next()
        .unwrap();
    let mut capable = 0;
    for (verb, how) in NOOPS {
        let prefix = format!("| `{verb}` | ");
        let row = capability
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .unwrap();
        match how {
            How::Binary(case) => {
                assert!(row.starts_with("Yes:"), "{verb}");
                assert_case_exists(case);
                capable += 1;
            }
            How::Source(reason) => {
                assert!(row.starts_with("No:"), "{verb}");
                assert!(!reason.is_empty());
            }
            _ => panic!("no-op inventory needs a case or incapability reason"),
        }
    }
    assert_eq!(capable, 9);
}

const CREATE: &[u8] = include_bytes!("../fixtures/cli_input_v1/document_create.json");

fn create_at(f: &Fixture, root: &Path, exit: i32, code: &str) {
    checked(
        &[
            "document",
            "create",
            "--repo",
            root.to_str().unwrap(),
            "--request-id",
            REQUEST,
            "--input",
            "-",
            "--json",
        ],
        &f.env,
        CREATE,
        exit,
        code,
        None,
    );
}

#[test]
fn document_create_root_refusals_reach_the_binary() {
    for (code, exit) in [
        ("bare_repository", 2),
        ("not_repository", 2),
        ("not_repository_root", 2),
        ("repository_inaccessible", 3),
    ] {
        let f = Fixture::new();
        let root = match code {
            "bare_repository" => {
                let root = f.env.home.path().join("bare");
                git2::Repository::init_bare(&root).unwrap();
                root
            }
            "not_repository" => f.env.home.path().to_owned(),
            "not_repository_root" => f.repo.root.join("docs"),
            "repository_inaccessible" => {
                fs::write(f.repo.repository.path().join("config"), "[invalid\n").unwrap();
                f.repo.root.clone()
            }
            _ => unreachable!(),
        };
        create_at(&f, &root, exit, code);
        assert!(!root.join("docs/new.md").exists());
    }
}

#[test]
fn document_create_authoring_refusals_reach_the_binary() {
    for code in [
        "invalid_configuration",
        "worktree_not_clean",
        "wrong_branch",
    ] {
        let f = Fixture::new();
        let config = f.repo.root.join(".manyhands/config.toml");
        match code {
            "invalid_configuration" => fs::write(config, "invalid = [").unwrap(),
            "worktree_not_clean" => {
                let mut bytes = fs::read(&config).unwrap();
                bytes.extend_from_slice(b"\n# external edit\n");
                fs::write(config, bytes).unwrap();
            }
            "wrong_branch" => {
                let commit = f.repo.repository.head().unwrap().peel_to_commit().unwrap();
                f.repo.repository.branch("other", &commit, false).unwrap();
                f.repo.repository.set_head("refs/heads/other").unwrap();
            }
            _ => unreachable!(),
        }
        let before = support::repository_and_worktree_snapshot(&f.repo);
        create_at(&f, &f.repo.root, 3, code);
        assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
    }
}

#[test]
fn document_create_without_identity_reaches_the_binary() {
    super::repository::require_no_system_identity();
    let f = Fixture::new();
    let mut config = git2::Config::open(&f.repo.repository.path().join("config")).unwrap();
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    drop(config);
    create_at(&f, &f.repo.root, 3, "identity_required");
    let branch = format!(
        "refs/heads/manyhands/document/{}",
        support::mutation::DOCUMENT_NEW
    );
    assert_eq!(
        f.repo.repository.find_reference(&branch).unwrap().target(),
        f.repo.repository.head().unwrap().target()
    );
}

#[test]
fn an_unopenable_data_directory_is_internal_error() {
    let f = Fixture::new();
    let path = f.env.home.path().join("file-data");
    fs::write(&path, b"not a directory").unwrap();
    let env = cli::CliEnv::new(path);
    let before = support::repository_and_worktree_snapshot(&f.repo);
    let out = run(
        &[
            "index",
            "refresh",
            "--repo",
            f.repo.root.to_str().unwrap(),
            "--request-id",
            REQUEST,
            "--json",
        ],
        &env,
        &[],
    );
    let value = cli::json(&out);
    assert_eq!(out.status, 1);
    assert_eq!(value["code"], "internal_error");
    support::schema::check_published("envelope.schema.json", &value).unwrap();
    assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
}

// R-13 authoritative example outcome table. Task 8 copies/links this table.
// Every row gets a fresh contract_repository, no remote, and executes (repairs
// first prepare and then confirm). Only observation fields are substituted.
//
// command            | fixture preparation                         | code | exit
// folder create      | absent docs/new-folder                      | ok   | 0
// document create    | example ID and docs/new.md absent            | ok   | 0
// document save      | DOCUMENT_A on primary                       | ok   | 0
// document move      | DOCUMENT_A; absent docs/moved.md on primary  | ok   | 0
// document repair    | marker-only file at example path            | ok   | 0
// ticket create      | example ID absent; relationship IDs unknown | ok   | 0
// ticket save        | TICKET_A on primary                         | ok   | 0
// ticket repair      | marker-only file at example ticket path     | ok   | 0
// ticket slug-assign | open TICKET_C on primary, no slug            | ok   | 0
struct Example {
    command: &'static str,
    stem: &'static str,
    selector: Option<&'static str>,
    typed_field: &'static str,
    code: &'static str,
    exit: i32,
}

const EXAMPLES: &[Example] = &[
    Example {
        command: "folder create",
        stem: "folder_create",
        selector: None,
        typed_field: "path",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "document create",
        stem: "document_create",
        selector: None,
        typed_field: "title",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "document save",
        stem: "document_save",
        selector: Some(items::DOCUMENT_A),
        typed_field: "body",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "document move",
        stem: "document_move",
        selector: Some(items::DOCUMENT_A),
        typed_field: "destination_path",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "document repair",
        stem: "document_repair",
        selector: None,
        typed_field: "source",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "ticket create",
        stem: "ticket_create",
        selector: None,
        typed_field: "title",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "ticket save",
        stem: "ticket_save",
        selector: Some(items::TICKET_A),
        typed_field: "body",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "ticket repair",
        stem: "ticket_repair",
        selector: None,
        typed_field: "source",
        code: "ok",
        exit: 0,
    },
    Example {
        command: "ticket slug-assign",
        stem: "ticket_slug_assign",
        selector: Some(items::TICKET_C),
        typed_field: "initials",
        code: "ok",
        exit: 0,
    },
];

fn example_input(case: &Example) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/cli_input_v1")
        .join(format!("{}.json", case.stem));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn input_commands() -> BTreeSet<String> {
    let f = Fixture::new();
    let help = checked(&["--help", "--json"], &f.env, &[], 0, "ok", None);
    help["data"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["delivered_by"] == "C3" && c["available"] == true)
        .filter(|c| {
            c["options"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["name"] == "--input")
        })
        .map(|c| c["command"].as_str().unwrap().to_owned())
        .collect()
}

fn input_inventory() -> BTreeSet<String> {
    let expected = input_commands();
    assert_eq!(expected.len(), 9);
    assert_eq!(
        expected,
        EXAMPLES.iter().map(|c| c.command.to_owned()).collect()
    );
    expected
}

fn input_call(
    f: &Fixture,
    case: &Example,
    input: &Value,
    json: bool,
    extra: &[&str],
) -> cli::CliRun {
    let (resource, verb) = case.command.split_once(' ').unwrap();
    let mut args = vec![
        resource,
        verb,
        "--repo",
        f.repo.root.to_str().unwrap(),
        "--input",
        "-",
    ];
    if let Some(id) = case.selector {
        args.extend(["--id", id]);
    }
    args.extend_from_slice(extra);
    if json {
        args.push("--json");
    }
    run(&args, &f.env, &serde_json::to_vec(input).unwrap())
}

fn assert_json_result(out: &cli::CliRun, command: &str, exit: i32, code: &str) -> Value {
    let value = cli::json(out);
    assert_eq!(out.status, exit, "{command}: {value}");
    assert_eq!(value["command"], command);
    assert_eq!(value["code"], code);
    support::schema::check_published("envelope.schema.json", &value).unwrap();
    value
}

fn assert_no_request(f: &Fixture) {
    checked(
        &["request", "show", "--request-id", REQUEST, "--json"],
        &f.env,
        &[],
        2,
        "request_not_found",
        None,
    );
}

#[test]
fn every_input_taking_c3_verb_refuses_malformed_input() {
    input_inventory();
    const VALUE: &str = "MALFORMED-VALUE-9c12";
    for case in EXAMPLES {
        for field in ["unexpected", case.typed_field] {
            for json in [false, true] {
                let f = Fixture::new();
                let mut input = example_input(case);
                input[field] = if field == "unexpected" {
                    json!(VALUE)
                } else {
                    json!([VALUE])
                };
                let before = support::repository_and_worktree_snapshot(&f.repo);
                let refs = f.refs("refs/");
                let out = input_call(&f, case, &input, json, &["--request-id", REQUEST]);
                assert_eq!(out.status, 2, "{} {field}", case.command);
                assert!(!String::from_utf8_lossy(&out.stdout).contains(VALUE));
                assert!(!String::from_utf8_lossy(&out.stderr).contains(VALUE));
                if json {
                    let value = assert_json_result(&out, case.command, 2, "invalid_input");
                    assert_eq!(
                        value["message"],
                        manyhands::results::ResultCode::InvalidInput.message()
                    );
                    assert_eq!(value["request_id"], REQUEST);
                } else {
                    assert!(out.stdout.is_empty());
                    let error = String::from_utf8_lossy(&out.stderr);
                    assert!(error.contains("invalid_input"), "{error}");
                    assert!(error.contains(field), "{error}");
                }
                assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
                assert_eq!(f.refs("refs/"), refs);
                assert_no_request(&f);
            }
        }
    }
}

#[test]
fn every_c3_verb_runs_in_human_mode_with_split_streams() {
    let cases = [
        ("folder create", "folder_create_has_human_output"),
        (
            "document create",
            "document_verbs_have_human_success_refusal_and_noop_output",
        ),
        (
            "document save",
            "document_verbs_have_human_success_refusal_and_noop_output",
        ),
        (
            "document move",
            "document_verbs_have_human_success_refusal_and_noop_output",
        ),
        ("document repair", "both_repairs_have_human_output"),
        (
            "ticket create",
            "ticket_verbs_have_human_success_refusal_and_fresh_noop_output",
        ),
        (
            "ticket save",
            "ticket_verbs_have_human_success_refusal_and_fresh_noop_output",
        ),
        ("ticket repair", "both_repairs_have_human_output"),
        (
            "ticket slug-assign",
            "ticket_verbs_have_human_success_refusal_and_fresh_noop_output",
        ),
        ("index refresh", "index_verbs_have_human_output"),
        ("index rebuild", "index_verbs_have_human_output"),
        (
            "path observe",
            "path_observe_gives_the_absent_token_for_an_empty_document_path",
        ),
        (
            "ticket check",
            "ticket_check_reports_resolved_unresolved_and_a_dependency_cycle",
        ),
    ];
    let f = Fixture::new();
    let help = checked(&["--help", "--json"], &f.env, &[], 0, "ok", None);
    let delivered: Vec<_> = help["data"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["delivered_by"] == "C3")
        .collect();
    assert!(delivered.iter().all(|c| c["available"] == true));
    assert_eq!(delivered.len(), 13);
    assert_eq!(
        set(delivered.iter().map(|c| c["command"].as_str().unwrap())),
        set(cases.iter().map(|(verb, _)| *verb))
    );
    for (_, case) in cases {
        assert_case_exists(case);
    }
    assert_case_exists("a_human_save_reports_its_progress_on_stderr");
}

const CONTENT_SENTINEL: &str = "MANYHANDS-SENTINEL-7f3a";
const TITLE_SENTINEL: &str = "PRIVATE-TITLE-1d8c";
const PATH_SENTINEL: &str = "private-path-6e21";
// Ticket repair paths must contain a canonical ULID; keep it distinct from deps.
const TICKET_PATH_SENTINEL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FZ8";
const INITIALS_SENTINEL: &str = "qx";
const DEPS_SENTINEL: &str = "01ARZ3NDEKTSV4RRFFQ69G5FZ9";

// Prepare the repository to fit the input, rather than rewriting example IDs,
// paths or source. Privacy runs may plant extra content in the existing item.
fn prepare_input(f: &Fixture, case: &Example, input: &mut Value, private: bool) {
    let mut files = Vec::new();
    if REPAIRS.contains(&case.command) {
        files.push((
            input["path"].as_str().unwrap().to_owned(),
            format!("---\nmanyhands_managed: true\n---\n{CONTENT_SENTINEL}\n"),
        ));
    }
    if case.command == "ticket slug-assign" {
        files.push((
            items::ticket_path(items::TICKET_C),
            items::ticket_source(items::TICKET_C, "Uncoded", ""),
        ));
    }
    if private
        && matches!(
            case.command,
            "document move" | "document save" | "ticket save"
        )
    {
        let path = if case.command.starts_with("document") {
            "docs/guide.md".to_owned()
        } else {
            items::ticket_path(items::TICKET_A)
        };
        let mut source = fs::read_to_string(f.repo.root.join(&path)).unwrap();
        source.push_str(CONTENT_SENTINEL);
        files.push((path, source));
    }
    if private && case.command == "ticket slug-assign" {
        files[0].1.push_str(CONTENT_SENTINEL);
    }
    if !files.is_empty() {
        for (path, source) in &files {
            items::write(&f.repo.root, path, source);
        }
        items::commit(
            &f.repo,
            &files.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
            items::COMMITTED_AT + 300,
        );
        let service = manyhands::repository::RepositoryService::open_at(f.data.path()).unwrap();
        items::refresh_completely(&service, &f.repo.root);
    }
    let (resource, _) = case.command.split_once(' ').unwrap();
    if input.get("observation").is_some() {
        let read = if let Some(id) = case.selector {
            f.checked(resource, "show", &["--id", id], &[], 0, "ok")
        } else {
            f.checked(
                "path",
                "observe",
                &["--path", input["path"].as_str().unwrap()],
                &[],
                0,
                "ok",
            )
        };
        input["observation"] = read["data"]["observation"].clone();
    }
    if input.get("destination_observation").is_some() {
        let read = f.checked(
            "path",
            "observe",
            &["--path", input["destination_path"].as_str().unwrap()],
            &[],
            0,
            "ok",
        );
        input["destination_observation"] = read["data"]["observation"].clone();
    }
}

// Output may name the fixture's own paths, whose random letters (or a
// `TMPDIR` that holds them) can spell the two-letter initials sentinel by
// chance. Remove those paths, and any `.tmpXXXXXX` name, before looking for a
// sentinel.
fn without_fixture_paths(text: &str, roots: &[&Path]) -> String {
    let mut kept = text.to_owned();
    let mut roots: Vec<String> = roots
        .iter()
        .flat_map(|root| {
            let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
            [
                root.to_string_lossy().into_owned(),
                canonical.to_string_lossy().into_owned(),
            ]
        })
        // Serialized JSON escapes a backslash (a Windows path, or any
        // `\qx`), so the escaped spelling is a root too.
        .flat_map(|root| {
            let escaped = serde_json::to_string(&root).unwrap();
            [root, escaped[1..escaped.len() - 1].to_owned()]
        })
        .collect();
    // Longest first, so a root inside another is removed whole.
    roots.sort_by_key(|root| std::cmp::Reverse(root.len()));
    for root in roots.iter().filter(|root| !root.is_empty()) {
        kept = kept.replace(root.as_str(), "<fixture>");
    }
    let mut parts = kept.split(".tmp");
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let random = part
            .char_indices()
            .take_while(|(_, c)| c.is_ascii_alphanumeric())
            .take(6)
            .last()
            .map_or(0, |(i, c)| i + c.len_utf8());
        result.push_str(&part[random..]);
    }
    result
}

fn assert_private(f: &Fixture, out: &cli::CliRun, json: bool, refusal: bool) {
    let roots = [f.repo.root.as_path(), f.data.path()];
    let stdout = without_fixture_paths(&String::from_utf8_lossy(&out.stdout), &roots);
    let stderr = without_fixture_paths(&String::from_utf8_lossy(&out.stderr), &roots);
    assert!(!stdout.contains(CONTENT_SENTINEL));
    assert!(!stderr.contains(CONTENT_SENTINEL));
    let diagnostic = if json {
        without_fixture_paths(cli::json(out)["message"].as_str().unwrap(), &roots)
    } else {
        stderr.clone()
    };
    for (name, sentinel) in [
        ("title", TITLE_SENTINEL),
        ("path", PATH_SENTINEL),
        ("ticket path", TICKET_PATH_SENTINEL),
        ("initials", INITIALS_SENTINEL),
        ("deps", DEPS_SENTINEL),
    ] {
        assert!(
            !diagnostic.contains(sentinel),
            "diagnostic leaked the {name} sentinel {sentinel}: {diagnostic}"
        );
        if refusal {
            assert!(
                !stdout.contains(sentinel),
                "stdout leaked the {name} sentinel {sentinel}: {stdout}"
            );
        }
    }
}

#[test]
fn fixture_paths_that_spell_the_initials_sentinel_are_not_leaks() {
    let root = Path::new("/tmp/reviewer-qx/.tmpAqxB12/repo");
    let text = format!(
        "repository {} and {}/x failed",
        root.display(),
        "/tmp/other-qx"
    );
    let kept = without_fixture_paths(&text, &[root, Path::new("/tmp/other-qx")]);
    assert!(!kept.contains(INITIALS_SENTINEL), "{kept}");
    // A sentinel outside the fixture's paths is still found.
    let leaked = without_fixture_paths(&format!("{text} qx"), &[root, Path::new("/tmp/other-qx")]);
    assert!(leaked.contains(INITIALS_SENTINEL));

    // Serialized output escapes backslashes in the same roots.
    let root = Path::new(r"C:\tmp\qx-run\repo");
    let json = json!({"scope": {"repository": root.display().to_string()}}).to_string();
    assert!(json.contains(r"C:\\tmp\\qx-run"), "{json}");
    let kept = without_fixture_paths(&json, &[root]);
    assert!(!kept.contains(INITIALS_SENTINEL), "{kept}");
    let leaked = without_fixture_paths(&format!("{json} qx"), &[root]);
    assert!(leaked.contains(INITIALS_SENTINEL));
}

fn execute_input(f: &Fixture, case: &Example, input: &Value, json: bool) -> cli::CliRun {
    let confirmation = if REPAIRS.contains(&case.command) {
        let out = input_call(f, case, input, true, &["--prepare"]);
        assert_private(f, &out, true, false);
        let preview = assert_json_result(&out, case.command, 0, "ok");
        Some(
            preview["data"]["confirmation_id"]
                .as_str()
                .unwrap()
                .to_owned(),
        )
    } else {
        None
    };
    let mut flags = vec!["--request-id", REQUEST];
    if let Some(id) = &confirmation {
        flags.extend(["--confirm", id]);
    }
    input_call(f, case, input, json, &flags)
}

#[test]
fn no_c3_verb_echoes_a_sentinel() {
    let expected = input_inventory();
    for json in [false, true] {
        let mut executed = BTreeSet::new();
        for case in EXAMPLES {
            let f = Fixture::new();
            let mut input = example_input(case);
            match case.command {
                "folder create" => input["path"] = format!("docs/{PATH_SENTINEL}").into(),
                "document create" => {
                    input["path"] = format!("docs/{PATH_SENTINEL}.md").into();
                    input["title"] = TITLE_SENTINEL.into();
                    input["body"] = CONTENT_SENTINEL.into();
                }
                "document save" => {
                    input["title"] = TITLE_SENTINEL.into();
                    input["body"] = CONTENT_SENTINEL.into();
                }
                "document move" => {
                    input["destination_path"] = format!("docs/{PATH_SENTINEL}.md").into()
                }
                "document repair" | "ticket repair" => {
                    let source = input["source"]
                        .as_str()
                        .unwrap()
                        .replace("title: Repaired", &format!("title: {TITLE_SENTINEL}"));
                    input["source"] = format!("{source}{CONTENT_SENTINEL}\n").into();
                    if case.command == "document repair" {
                        input["path"] = format!("docs/{PATH_SENTINEL}.md").into();
                    } else {
                        input["path"] = items::ticket_path(TICKET_PATH_SENTINEL).into();
                        input["source"] = input["source"]
                            .as_str()
                            .unwrap()
                            .replace(support::repair::TICKET_MARKER, TICKET_PATH_SENTINEL)
                            .into();
                    }
                }
                "ticket create" | "ticket save" => {
                    input["title"] = TITLE_SENTINEL.into();
                    input["body"] = CONTENT_SENTINEL.into();
                    input["deps"] = json!([DEPS_SENTINEL]);
                    if case.command == "ticket create" {
                        input["initials"] = INITIALS_SENTINEL.into();
                    }
                }
                "ticket slug-assign" => input["initials"] = INITIALS_SENTINEL.into(),
                _ => panic!("uncovered privacy verb"),
            }
            prepare_input(&f, case, &mut input, true);

            // All planted values also pass through a CLI-built refusal, before
            // execution. The field name is public; its value remains private.
            let mut refused = input.clone();
            refused["unexpected"] = CONTENT_SENTINEL.into();
            let before = support::repository_and_worktree_snapshot(&f.repo);
            let out = input_call(&f, case, &refused, json, &["--request-id", REQUEST]);
            assert_eq!(out.status, 2);
            assert_private(&f, &out, json, true);
            assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
            assert_no_request(&f);

            let out = execute_input(&f, case, &input, json);
            assert_eq!(
                out.status,
                0,
                "{}: {}",
                case.command,
                String::from_utf8_lossy(&out.stderr)
            );
            assert_private(&f, &out, json, false);
            if json {
                assert_json_result(&out, case.command, 0, "ok");
            } else {
                assert!(!out.stdout.is_empty());
                assert!(String::from_utf8_lossy(&out.stderr).contains("progress:"));
            }
            // A preview/no-op/refusal cannot satisfy this execution inventory.
            let record = f.request(REQUEST);
            assert_eq!(record["data"]["state"], "finished");
            assert_eq!(record["data"]["result"]["code"], "ok");
            if case.command == "folder create" {
                assert!(f.repo.root.join(input["path"].as_str().unwrap()).is_dir());
            } else {
                assert_eq!(
                    record["data"]["result"]["effects"]["checkpoint"],
                    "committed"
                );
                let data = &record["data"]["result"]["data"];
                let context = items::context_worktree(&f.repo.root, data["id"].as_str().unwrap());
                let written =
                    fs::read_to_string(context.join(data["path"].as_str().unwrap())).unwrap();
                assert!(
                    written.contains(CONTENT_SENTINEL),
                    "sentinel must actually reach the owned file"
                );
            }
            support::mutation::assert_request_stores_exclude(f.data.path(), &[CONTENT_SENTINEL]);
            assert!(executed.insert(case.command.to_owned()));
        }
        assert_eq!(executed, expected, "only successful executions count");

        // R-17 specifically includes a refusal after the save patch's fill read.
        let f = Fixture::new();
        let case = Example {
            command: "ticket save",
            selector: Some(items::DOCUMENT_A),
            ..EXAMPLES[6]
        };
        let input = json!({"observation": show(&f)["observation"], "body": CONTENT_SENTINEL, "deps": [DEPS_SENTINEL]});
        assert!(input.get("title").is_none());
        let before = support::repository_and_worktree_snapshot(&f.repo);
        let out = input_call(&f, &case, &input, json, &["--request-id", REQUEST]);
        assert_eq!(out.status, 2);
        assert_private(&f, &out, json, true);
        if json {
            let value = assert_json_result(&out, "ticket save", 2, "item_not_found");
            assert_eq!(value["scope"]["item_id"], items::DOCUMENT_A);
            assert_eq!(value["request_id"], REQUEST);
        } else {
            assert!(out.stdout.is_empty());
            assert!(String::from_utf8_lossy(&out.stderr).contains("item_not_found"));
        }
        assert_no_request(&f);
        assert_eq!(support::repository_and_worktree_snapshot(&f.repo), before);
        support::mutation::assert_request_stores_exclude(f.data.path(), &[CONTENT_SENTINEL]);
    }
}

#[test]
fn every_c3_example_input_runs() {
    input_inventory();
    for case in EXAMPLES {
        let f = Fixture::new();
        let original = example_input(case);
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("schemas/input/v1");
        support::schema::check(&directory, &format!("{}.schema.json", case.stem), &original)
            .unwrap();
        let mut input = original.clone();
        prepare_input(&f, case, &mut input, false);
        let mut restored = input.clone();
        for field in ["observation", "destination_observation"] {
            if let Some(value) = original.get(field) {
                assert_ne!(
                    input[field], *value,
                    "{} {field} must be observed",
                    case.command
                );
                restored[field] = value.clone();
            }
        }
        assert_eq!(
            restored, original,
            "non-observation example fields must remain unchanged"
        );
        support::schema::check(&directory, &format!("{}.schema.json", case.stem), &input).unwrap();
        let out = execute_input(&f, case, &input, true);
        let value = assert_json_result(&out, case.command, case.exit, case.code);
        assert_eq!(value["request_id"], REQUEST);
        assert_eq!(f.request(REQUEST)["data"]["state"], "finished");
    }
}
