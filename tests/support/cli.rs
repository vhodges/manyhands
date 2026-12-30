//! Real CLI children, isolated from the developer's home and application data.

use std::{
    ffi::OsStr,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use git2::{Config, Repository, RepositoryInitOptions, Signature, Time};
use serde_json::Value;

use super::{TestRepository, golden};

pub struct CliEnv {
    pub home: tempfile::TempDir,
    pub data: PathBuf,
    current_dir: Option<PathBuf>,
    use_data_dir: bool,
    columns: Option<u16>,
    /// The factory directory a test gives the CLI. None: a path that is not
    /// there, so that no run reaches a real factory directory.
    factory: Option<PathBuf>,
    /// The `PATH` a test gives the CLI. None: the test process's own.
    path: Option<std::ffi::OsString>,
}

impl CliEnv {
    pub fn new(data: PathBuf) -> Self {
        Self {
            home: tempfile::tempdir().unwrap(),
            data,
            current_dir: None,
            use_data_dir: true,
            columns: None,
            factory: None,
            path: None,
        }
    }

    pub fn in_dir(mut self, dir: PathBuf) -> Self {
        self.current_dir = Some(dir);
        self
    }

    pub fn without_data_dir(mut self) -> Self {
        self.use_data_dir = false;
        self
    }

    pub fn with_columns(mut self, columns: u16) -> Self {
        self.columns = Some(columns);
        self
    }

    /// The directory the CLI keeps the factory's approvals in.
    pub fn with_factory_dir(mut self, directory: PathBuf) -> Self {
        self.factory = Some(directory);
        self
    }

    /// The `PATH` the CLI is run with, where a test gives it tools of its own.
    #[allow(dead_code)]
    pub fn with_path(mut self, path: std::ffi::OsString) -> Self {
        self.path = Some(path);
        self
    }
}

pub struct CliRun {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: i32,
}

pub fn cli_command(args: &[&OsStr], env: &CliEnv) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_manyhands-cli"));
    command.args(args);
    cli_environment(&mut command, env);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is async-signal-safe; this closure allocates nothing
        // and touches no locks inherited from the multithreaded test process.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0000_0008); // DETACHED_PROCESS
    }
    command
}

pub fn cli_environment(command: &mut Command, env: &CliEnv) {
    command.env_remove("MANYHANDS_DATA_DIR");
    if env.use_data_dir {
        command.env("MANYHANDS_DATA_DIR", &env.data);
    }
    // The factory directory is never the developer's: by default it is a path
    // under the environment's own directory that nothing creates.
    command.env_remove("MANYHANDS_FACTORY_DIR");
    command.env(
        "MANYHANDS_FACTORY_DIR",
        env.factory
            .clone()
            .unwrap_or_else(|| env.home.path().join("no-factory-directory")),
    );
    if let Some(columns) = env.columns {
        command.env("COLUMNS", columns.to_string());
    }
    if let Some(path) = &env.path {
        command.env("PATH", path);
    }
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy().to_ascii_uppercase();
        if ["GIT_", "SSH_", "GCM_"]
            .iter()
            .any(|prefix| text.starts_with(prefix))
        {
            command.env_remove(name);
        }
    }
    for name in ["HOME", "USERPROFILE"] {
        command.env(name, env.home.path());
    }
    for (name, directory) in [
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("APPDATA", "appdata"),
        ("LOCALAPPDATA", "localappdata"),
    ] {
        let path = env.home.path().join(directory);
        fs::create_dir_all(&path).unwrap();
        command.env(name, path);
    }
    // R-5: these isolate Git's environment, not libgit2's system search path
    // in the child. Repository fixtures supply their own local identity.
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", env.home.path().join(".gitconfig"))
        .current_dir(env.current_dir.as_deref().unwrap_or(env.home.path()))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
}

pub fn run_cli(args: &[&OsStr], env: &CliEnv) -> CliRun {
    collect_cli(cli_command(args, env).spawn().unwrap())
}

pub fn run_cli_with_stdin(args: &[&OsStr], env: &CliEnv, stdin: &[u8]) -> CliRun {
    let mut child = cli_command(args, env)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    let bytes = stdin.to_vec();
    let writer = thread::spawn(move || {
        let _ = pipe.write_all(&bytes);
    });
    let result = collect_cli(child);
    writer.join().unwrap();
    result
}

pub fn collect_cli(mut child: std::process::Child) -> CliRun {
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    let readers: Vec<_> = [
        (true, Box::new(stdout) as Box<dyn Read + Send>),
        (false, Box::new(stderr) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .map(|(is_stdout, mut pipe)| {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = pipe.read_to_end(&mut bytes).map(|_| bytes);
            let _ = sender.send((is_stdout, result));
        })
    })
    .collect();
    drop(sender);
    // A hang bound, not a speed check: 120 s, where it was 30 s, which
    // Windows' free runners outran under the regression profile's load
    // (vh-qvz7e; the whole golden path took 50 s there).
    let deadline = Instant::now() + Duration::from_secs(120);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("CLI exceeded 120 seconds");
        }
        thread::sleep(Duration::from_millis(5));
    };
    // Both pipes must close within the same second after the child is reaped.
    let eof_deadline = Instant::now() + Duration::from_secs(1);
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    for _ in 0..2 {
        let (is_stdout, result) = receiver
            .recv_timeout(eof_deadline.saturating_duration_since(Instant::now()))
            .expect("CLI output did not reach EOF within one second of exit");
        if is_stdout {
            stdout = result.unwrap();
        } else {
            stderr = result.unwrap();
        }
    }
    for reader in readers {
        reader.join().unwrap();
    }
    CliRun {
        stdout,
        stderr,
        status: status.code().expect("CLI terminated without an exit code"),
    }
}

pub fn json(run: &CliRun) -> Value {
    assert!(
        run.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let text = std::str::from_utf8(&run.stdout).unwrap();
    assert!(text.ends_with('\n'), "JSON output must end with a newline");
    assert_eq!(text.bytes().filter(|byte| *byte == b'\n').count(), 1);
    let value: Value = serde_json::from_str(text).unwrap();
    assert!(value.is_object(), "CLI output must be one JSON object");
    value
}

pub const CLI_CASES: &[&str] = &[
    "context_retire_index_pending",
    "document_repair_preview",
    "ticket_repair_preview",
    "document_repair_ok",
    "ticket_repair_ok",
    "document_repair_identity_ambiguous",
    "ticket_repair_external_change",
    "ticket_create_ok",
    "ticket_create_relationship_cycle",
    "ticket_save_ok",
    "ticket_save_item_not_found",
    "ticket_save_ticket_closed",
    "ticket_slug_assign_ok",
    "ticket_slug_assign_slug_already_assigned",
    "document_create_ok",
    "document_create_occupied_path",
    "document_save_ok",
    "document_save_item_not_found",
    "document_save_repository_not_registered",
    "document_move_ok",
    "document_move_occupied_path",
    "index_refresh_ok",
    "index_rebuild_ok",
    "index_refresh_usage_error",
    "index_rebuild_usage_error",
    "folder_create_ok",
    "folder_create_occupied_path",
    "path_observe_ok",
    "path_observe_invalid_path",
    "ticket_check_ok",
    "ticket_check_invalid_id",
    "host_observe",
    "host_approve_prepare",
    "host_approve",
    "host_approve_host_mismatch",
    "host_approve_host_replacement_required",
    "host_replace_prepare",
    "host_replace",
    "key_import",
    "key_generate",
    "key_generate_unlock_required",
    "key_select",
    "key_clear",
    "key_remove",
    "key_delete_prepare",
    "key_delete",
    "repo_create_prepare",
    "repo_create_empty_prepare",
    "repo_create",
    "repo_enable_prepare",
    "repo_enable",
    "repo_create_identity_required",
    "repo_enable_identity_required",
    "repo_remove_prepare",
    "repo_remove",
    "repo_identity_set_prepare",
    "repo_identity_set",
    "remote_add",
    "remote_select",
    "remote_select_clear",
    "remote_remove_prepare",
    "remote_remove",
    "request_show",
    "request_show_accepted",
    "request_cancel",
    "cli_document_list",
    "cli_document_show",
    "cli_document_show_nonconforming",
    "cli_ticket_show_invalid_context",
    "cli_document_folder_list",
    "cli_ticket_list",
    "cli_ticket_show",
    "cli_comment_list",
    "cli_repo_list",
    "cli_repo_inspect",
    "cli_repo_identity",
    "cli_remote_list",
    "cli_key_list",
    "cli_key_show",
    "cli_key_public",
    "cli_host_list",
    "cli_host_inspect",
    "cli_index_status",
    "cli_poll_status",
    "context_observe_local",
    "context_observe_local_unknown",
    "context_observe_local_no_context",
    "context_show_local",
    "context_show_local_unknown",
    "context_show_local_remote_operation",
    "context_show_local_token_tampered",
    "context_sync_local_noop",
    "context_resolve_local",
    "context_resolve_local_cancelled",
    "context_resolve_local_unknown_token",
    "context_resolve_local_external_only",
    "context_resolve_local_after_partial",
    "context_resolve_local_request_mismatch",
    "context_resolve_local_incomplete",
    "context_resolve_local_stale",
    "context_operation_resume_original_request_required",
    "context_resolve_local_input_failure",
    "context_operation_abandon_refused",
    "help_context_resolve_local",
    "context_sync_local_unrelated",
    "context_sync_local_closures",
    "context_sync_local_unsupported",
    "context_sync_local_discovery_pending",
    "context_sync_local_fast_forward",
    "context_sync_local_merge",
    "context_sync_local_request_mismatch",
    "context_sync_local_malformed",
    "context_sync_local_stale",
    "context_sync_local_dirty",
    "context_sync_local_identity_required",
    "context_sync_local_conflict",
    "context_sync_local_external_only",
    "context_sync_local_busy",
    "context_sync_local_cancelled",
    "context_sync_local_closure_past_closing",
    "context_sync_local_input_failure",
    "help_context_observe_local",
    "help_context_show_local",
    "help_context_sync_local",
    "poll_once_fast_forward_and_materialize",
    "poll_once_dirty",
    "poll_once_diverged",
    "poll_once_malformed",
    "poll_once_remotely_deleted",
    "poll_once_closed_ticket",
    "poll_once_host_stop",
    "poll_once_unlock_stop",
    "poll_once_no_remote",
    "poll_once_request_mismatch",
    "poll_once_busy",
    "help_poll_once",
    "help_poll_configure",
    "help_poll_pause",
    "help_poll_resume",
    "poll_pause_usage",
    "poll_pause_request_mismatch",
    "poll_resume_suspended",
    "poll_configure_out_of_range",
    "cli_operation_list",
    "cli_operation_show",
    "cli_id_new",
    "cli_failure_invalid_path",
    "cli_failure_not_repository",
    "cli_failure_not_repository_root",
    "cli_failure_bare_repository",
    "cli_failure_repository_not_registered",
    "cli_failure_repository_before_id",
    "cli_failure_invalid_key_id",
    "cli_failure_invalid_operation_id",
    "cli_failure_key_not_found",
    "cli_failure_authority_not_found",
    "cli_failure_operation_not_found",
    "cli_failure_public_key_unavailable",
    "cli_failure_repository_inaccessible",
    "cli_failure_index_unavailable",
    "help_resource_ticket",
    "help_root",
    "help_ticket_close",
    "help_ticket_withdraw_closure",
    "help_document_promote",
    "help_ticket_list",
    "cli_ticket_ready",
    "cli_ticket_blocked",
    "cli_ticket_deps",
    "cli_ticket_children",
    "cli_ticket_cycles",
    "cli_ticket_plan",
    "cli_ticket_critical_path",
    "cli_ticket_find",
    "usage_unknown_command",
    "usage_unknown_option",
    "version",
    "repo_sync_publication_remote_required",
    "item_sync_item_not_found",
    "operation_resume_operation_not_found",
    "operation_resume_ok",
    "operation_abandon_preview",
    "operation_abandon_ok",
    "comment_add_ok",
    "comment_add_ticket_closed",
    "comment_add_invalid_input",
    "conflict_show_operation_not_found",
    "conflict_show_invalid_input",
    "conflict_resolve_invalid_input",
    "item_republish_publication_remote_required",
    "item_sync_ok",
    "repo_sync_ok",
    "operation_resume_comment_ok",
    "conflict_show_ok",
    "conflict_resolve_ok",
    "item_republish_preview",
    "item_republish_ok",
    "document_promote_preview",
    "ticket_close_preview",
    "document_promote_local_only",
    "ticket_close_local_only",
    "ticket_close_made_ready",
    "document_promote_blocked",
    "ticket_close_blocked",
    "document_promote_identity_required",
    "ticket_close_identity_required",
    "document_promote_invalid_id",
    "ticket_close_invalid_id",
    "document_promote_already_contained",
    "ticket_close_already_contained",
    "document_promote_request_mismatch",
    "ticket_close_request_mismatch",
    "ticket_close_checkpoint_merge_refused",
    "ticket_close_prepare_held",
    "ticket_close_pull_request_preview",
    "document_promote_pull_request_preview",
    "document_promote_pull_request_blocked",
    "ticket_withdraw_closure_ticket_closed",
    "ticket_withdraw_closure_publication_remote_required",
    "context_cleanup_preview",
    "context_cleanup_blocked",
    "context_cleanup_ok_no_remote",
    "agent_list",
    "agent_show",
    "agent_check",
    "queue_list",
    "queue_show",
    "factory_approve_list",
    "factory_abandon_close",
    "factory_approve",
    "factory_check",
    "factory_clear",
    "factory_follow",
    "factory_login",
    "factory_resume",
    "factory_run",
    "factory_run_sandbox_unavailable",
    "factory_setup",
    "factory_status",
    "factory_stop",
    "skills_install_preview",
];
pub const CLI_TEXT_CASES: &[&str] = &[
    "factory_approve_list_text",
    "context_cleanup_blocked_text",
    "poll_once_retirement_stopped_text",
    "context_observe_local_text",
    "context_observe_local_unknown_text",
    "context_observe_local_no_context_text",
    "context_show_local_text",
    "context_show_local_unknown_text",
    "context_show_local_remote_operation_text",
    "context_show_local_token_human",
    "context_sync_local_noop_text",
    "context_resolve_local_text",
    "context_resolve_local_external_only_text",
    "context_resolve_local_unknown_token_text",
    "context_resolve_local_after_partial_text",
    "context_resolve_local_incomplete_text",
    "context_resolve_local_stale_text",
    "context_sync_local_unrelated_text",
    "context_sync_local_closures_text",
    "context_sync_local_unsupported_text",
    "context_sync_local_merge_text",
    "context_sync_local_request_mismatch_text",
    "context_sync_local_malformed_text",
    "context_sync_local_stale_text",
    "context_sync_local_dirty_text",
    "context_sync_local_identity_required_text",
    "context_sync_local_conflict_text",
    "context_sync_local_external_only_text",
    "context_sync_local_input_failure_text",
    "document_repair_text",
    "ticket_repair_text",
    "ticket_create_text",
    "ticket_save_text",
    "ticket_slug_assign_text",
    "document_create_text",
    "document_save_text",
    "document_move_text",
    "index_refresh_text",
    "index_rebuild_text",
    "folder_create_text",
    "path_observe_text",
    "ticket_check_text",
    "host_observe_text",
    "repo_create_prepare_text",
    "remote_add_text",
    "remote_select_identity_required_text",
    "help_root_text",
    "version_text",
    "ticket_list_text",
    "item_not_found_text",
    "item_sync_text",
    "repo_sync_text",
    "operation_resume_text",
    "operation_abandon_text",
    "comment_add_text",
    "item_republish_text",
    "conflict_resolve_text",
    "conflict_show_text",
    "poll_once_fast_forward_text",
    "poll_once_dirty_text",
    "poll_once_malformed_text",
    "poll_once_host_stop_text",
    "poll_once_unlock_stop_text",
    "poll_once_no_remote_text",
    "poll_once_request_mismatch_text",
    "poll_once_busy_text",
    "poll_pause_text",
    "poll_pause_noop_text",
    "poll_pause_request_mismatch_text",
    "poll_resume_noop_text",
    "poll_resume_suspended_text",
    "poll_configure_text",
    "poll_configure_invalid_text",
    "poll_configure_out_of_range_text",
    "document_promote_preview_text",
    "ticket_close_preview_text",
    "document_promote_pull_request_preview_text",
    "document_promote_pull_request_blocked_text",
    "document_promote_local_only_text",
    "ticket_close_local_only_text",
    "ticket_close_made_ready_text",
    "document_promote_blocked_text",
    "ticket_close_blocked_text",
    "document_promote_identity_required_text",
    "ticket_close_identity_required_text",
    "document_promote_request_mismatch_text",
    "ticket_close_request_mismatch_text",
    "ticket_close_checkpoint_merge_refused_text",
    "ticket_close_prepare_conflict_text",
    "document_promote_prepare_conflict_text",
    "document_promote_already_contained_text",
    "ticket_close_prepare_context_missing_text",
    "document_promote_prepare_context_missing_text",
    "ticket_close_prepare_held_text",
    "ticket_close_prepare_primary_missing_text",
    "ticket_close_prepare_primary_ahead_text",
    "ticket_close_prepare_remote_unknown_text",
    "agent_list_text",
];
pub const CLI_REPOSITORY_VALUES: &[&str] = &["required", "refused"];

pub fn cli_fixture_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cli_v1")
}

/// A run's stdout, as text.
pub fn stdout(run: &CliRun) -> &str {
    std::str::from_utf8(&run.stdout).unwrap()
}

/// A run's stderr, as text.
pub fn stderr(run: &CliRun) -> &str {
    std::str::from_utf8(&run.stderr).unwrap()
}

/// A run as a text golden holds it: stdout, stderr, then the exit status.
pub fn run_text(run: &CliRun) -> String {
    format!(
        "{}--- stderr\n{}--- exit {}\n",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr),
        run.status
    )
}

/// `text` with each word replaced by what `word` makes of it. A word is a run
/// of alphanumerics and `joining` characters.
pub fn scrub_text(text: &str, joining: &[char], word: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_alphanumeric() || joining.contains(&character) {
            current.push(character);
        } else {
            out.push_str(&word(&current));
            current.clear();
            out.push(character);
        }
    }
    out.push_str(&word(&current));
    out
}

/// The text golden `name` of `run`: its text with each `(value, label)` of
/// `replaced` put in, then its words scrubbed as `scrub_text` does.
pub fn text_golden_scrubbed(
    name: &str,
    run: &CliRun,
    replaced: &[(&str, &str)],
    joining: &[char],
    word: impl Fn(&str) -> String,
) {
    let mut text = run_text(run);
    for (value, label) in replaced {
        text = replace_path_prefix(&text, value, label);
    }
    assert_cli_text_golden(name, &scrub_text(&text, joining, word), &[]);
}

pub fn assert_cli_golden(name: &str, value: &Value, placeholders: &[(&str, &str)]) {
    assert!(CLI_CASES.contains(&name), "{name}: not in CLI_CASES");
    assert_fixture(name, "json", &golden::render(value, placeholders));
}

pub fn assert_cli_text_golden(name: &str, text: &str, placeholders: &[(&str, &str)]) {
    assert!(
        CLI_TEXT_CASES.contains(&name),
        "{name}: not in CLI_TEXT_CASES"
    );
    // Apply the shared placeholder validation/order to each replacement, then
    // substitute within human lines (JSON normalization only replaces values).
    let mut placeholders = placeholders.to_vec();
    placeholders.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
    let mut actual = text.to_owned();
    for (value, replacement) in placeholders {
        let normalized: String = serde_json::from_str(&golden::render(
            &Value::String(value.to_owned()),
            &[(value, replacement)],
        ))
        .unwrap();
        actual = replace_path_prefix(&actual, value, &normalized);
    }
    assert_fixture(name, "txt", &actual);
}

/// `text` with each `value` replaced by `replacement`. What follows a value
/// as the rest of an absolute path (up to whitespace) is written with `/`, as
/// `golden::render` writes the rest of a path in a JSON string: the platform
/// writes it with its own separator, and the fixtures are one for all.
fn replace_path_prefix(text: &str, value: &str, replacement: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(value) {
        out.push_str(&rest[..at]);
        out.push_str(replacement);
        rest = &rest[at + value.len()..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (tail, after) = rest.split_at(end);
        if std::path::MAIN_SEPARATOR == '\\' && tail.starts_with(['/', '\\']) {
            out.push_str(&tail.replace('\\', "/"));
        } else {
            out.push_str(tail);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn assert_fixture(name: &str, extension: &str, actual: &str) {
    let path = cli_fixture_directory().join(format!("{name}.{extension}"));
    if golden::update_requested(
        std::env::var_os(golden::UPDATE_VARIABLE).as_deref(),
        std::env::var_os("CI").as_deref(),
    ) {
        fs::create_dir_all(cli_fixture_directory()).unwrap();
        fs::write(path, actual).unwrap();
        return;
    }
    let expected = fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "{name}: cannot read {}: {error}; set {}=1 to write it",
            path.display(),
            golden::UPDATE_VARIABLE
        )
    });
    assert!(
        expected == actual.as_bytes(),
        "{name}: differs from {}\n--- expected\n{}\n--- actual\n{actual}",
        path.display(),
        String::from_utf8_lossy(&expected)
    );
}

pub fn born_repository_in(parent: &Path, name: &str) -> TestRepository {
    // The root is made under the parent in its canonical form: the library
    // stores the canonical root, and a test compares what it stored.
    let tempdir = tempfile::tempdir_in(super::canonical_path(parent)).unwrap();
    let root = tempdir.path().join(name);
    let mut options = RepositoryInitOptions::new();
    options.initial_head("main");
    let repository = Repository::init_opts(&root, &options).unwrap();
    let mut config = Config::open(&repository.path().join("config")).unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    config.set_str("user.name", "Manyhands Test").unwrap();
    config
        .set_str("user.email", "manyhands-test@example.invalid")
        .unwrap();
    fs::write(root.join("fixture.txt"), "fixture\n").unwrap();
    let mut index = repository.index().unwrap();
    index.add_path(Path::new("fixture.txt")).unwrap();
    let tree_id = index.write_tree().unwrap();
    let tree = repository.find_tree(tree_id).unwrap();
    let signature = Signature::new(
        "Manyhands Test",
        "manyhands-test@example.invalid",
        &Time::new(0, 0),
    )
    .unwrap();
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "Initial fixture commit",
            &tree,
            &[],
        )
        .unwrap();
    drop(tree);
    repository.index().unwrap().write().unwrap();
    TestRepository {
        repository,
        root,
        tempdir,
    }
}
