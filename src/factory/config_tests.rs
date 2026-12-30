use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tempfile::TempDir;

use super::harness::built_in_harnesses;

#[cfg(unix)]
use super::RefusedRoots;
#[cfg(unix)]
use super::config::refuse_with;
use super::{
    AgentWorkers, CONFIG_FILE, CONFIG_TEMPLATE, ConfigProblem, ConfigProblemCode, ErrorEvent,
    FactoryConfig, HarnessSpec, Login, Rails, RepositoryEntry, RepositoryUrl, parse_factory_config,
    read_factory_config, valid_worker_name,
};
use super::{default_clone_to, refuse_shared_clones};
#[cfg(target_os = "linux")]
use super::{refuse_sandbox_paths, runnable_harnesses};

/// A row: its label, the text, and the (key, code) pairs it must give.
type Row = (&'static str, String, Vec<(&'static str, &'static str)>);

/// A valid file's operator and first repository, which the rows add to.
const OPERATOR: &str = "operator = \"Ada Lovelace <ada@example.com>\"\n";
const REPOSITORY: &str = "[[repository]]\nname = \"hub\"\nurl = \"git@example.com:org/hub.git\"\n";

/// The problems of `text` as (key, code) pairs, in order; empty for a valid
/// file.
fn problems_of(text: &str) -> Vec<(String, &'static str)> {
    match parse_factory_config(text) {
        Ok(_) => Vec::new(),
        Err(problems) => pairs(&problems),
    }
}

fn pairs(problems: &[ConfigProblem]) -> Vec<(String, &'static str)> {
    problems
        .iter()
        .map(|problem| (problem.key.clone(), problem.code.as_str()))
        .collect()
}

fn entry(name: &str, url: &str) -> RepositoryEntry {
    RepositoryEntry {
        name: name.to_owned(),
        url: RepositoryUrl::parse(url).expect("a valid URL"),
        url_text: url.to_owned(),
        path: None,
        path_defaulted: false,
    }
}

fn workers(agent: &str, names: &[&str]) -> AgentWorkers {
    AgentWorkers {
        agent: agent.to_owned(),
        workers: names.iter().map(|name| (*name).to_owned()).collect(),
    }
}

/// A full file, a minimal one, and the template: what each gives.
#[test]
fn the_settings_parse() {
    let full = concat!(
        "operator = \"Ada Lovelace <ada@example.com>\"\n",
        "notify = [\"notify-send\", \"Manyhands\"]\n",
        "poll_interval_seconds = 120\n",
        "\n",
        "[[repository]]\n",
        "name = \"hub\"\n",
        "url = \"git@example.com:org/hub.git\"\n",
        "\n",
        "[[repository]]\n",
        "name = \"tools\"\n",
        "url = \"ssh://git@example.com:2222/org/tools\"\n",
        "\n",
        "[agents.implementer]\n",
        "workers = [\"Grace Hopper\", \"Ada\"]\n",
        "\n",
        "[agents.reviewer]\n",
        "workers = [\"Seven of Nine\"]\n",
    );
    let expected = FactoryConfig {
        operator: "Ada Lovelace <ada@example.com>".to_owned(),
        notify: Some(vec!["notify-send".to_owned(), "Manyhands".to_owned()]),
        poll_interval: Duration::from_secs(120),
        repositories: vec![
            entry("hub", "git@example.com:org/hub.git"),
            entry("tools", "ssh://git@example.com:2222/org/tools"),
        ],
        agents: vec![
            workers("implementer", &["Grace Hopper", "Ada"]),
            workers("reviewer", &["Seven of Nine"]),
        ],
        rails: Rails::default(),
        harnesses: built_in_harnesses().into(),
        sandbox_paths: vec![],
        nix_daemon: false,
    };
    assert_eq!(parse_factory_config(full), Ok(expected));

    // The agents keep the file's order, not the alphabet's.
    let reversed = format!(
        "{OPERATOR}{REPOSITORY}\n[agents.zeta]\nworkers = [\"Zed\"]\n\n[agents.alpha]\nworkers = [\"Alf\"]\n"
    );
    let config = parse_factory_config(&reversed).expect("valid");
    let order: Vec<&str> = config.agents.iter().map(|a| a.agent.as_str()).collect();
    assert_eq!(order, ["zeta", "alpha"]);

    let minimal = format!("{OPERATOR}{REPOSITORY}");
    let expected = FactoryConfig {
        operator: "Ada Lovelace <ada@example.com>".to_owned(),
        notify: None,
        poll_interval: Duration::from_secs(300),
        repositories: vec![entry("hub", "git@example.com:org/hub.git")],
        agents: Vec::new(),
        rails: Rails::default(),
        harnesses: built_in_harnesses().into(),
        sandbox_paths: vec![],
        nix_daemon: false,
    };
    assert_eq!(parse_factory_config(&minimal), Ok(expected));

    // The template is TOML, and as written lacks only what a person must say.
    CONFIG_TEMPLATE
        .parse::<toml::Table>()
        .expect("the template is TOML");
    assert_eq!(
        problems_of(CONFIG_TEMPLATE),
        [
            ("operator".to_owned(), "missing_key"),
            ("repository".to_owned(), "missing_key"),
        ]
    );
    // Its example lines are the ones that start with a single `# `; the lines
    // of prose start with `##`. Uncommented, they are a valid file.
    let uncommented: String = CONFIG_TEMPLATE
        .lines()
        .map(|line| line.strip_prefix("# ").unwrap_or(line))
        .map(|line| format!("{line}\n"))
        .collect();
    let config = parse_factory_config(&uncommented).expect("the template's examples are valid");
    assert!(!config.operator.is_empty());
    assert!(config.notify.is_some());
    assert!(!config.repositories.is_empty());
    assert!(!config.agents.is_empty());
    // The template's harness examples: a custom harness with every key of
    // Part A, and a built-in adjusted by one.
    let names: Vec<&str> = config.harnesses.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["claude", "codex", "opencode", "my-tool"]);
    let custom = &config.harnesses[3];
    assert_eq!(
        custom.environment,
        [("MY_TOOL_HOME".to_owned(), "{home}/.my-tool".to_owned())]
    );
    assert_eq!(
        custom.rate_limit_patterns,
        ["rate limit", "too many requests"]
    );
    assert_eq!(custom.home_sources, ["~/.my-tool/skills"]);
    assert_eq!(custom.rewrite, [PathBuf::from(".my-tool/config.json")]);
    assert_eq!(
        custom.login,
        Some(Login::Shared {
            command: own(&["my-tool", "login"]),
            files: vec![PathBuf::from(".my-tool/auth.json")],
            links: vec![PathBuf::from(".my-tool/auth.json")],
        })
    );
    assert_eq!(config.harnesses[1].rate_limit_patterns, ["usage limit"]);
    assert_eq!(config.harnesses[1].error_event, Some(ErrorEvent::Codex));
    // The two new problem codes come last, after `invalid_sandbox_path`.
    assert_eq!(ConfigProblemCode::ALL.len(), 23);
    let last: Vec<&str> = ConfigProblemCode::ALL[20..]
        .iter()
        .map(|code| code.as_str())
        .collect();
    assert_eq!(
        last,
        [
            "invalid_sandbox_path",
            "invalid_pattern",
            "invalid_variable"
        ]
    );
    // A file with no table, and none at all, has the three built-ins.
    assert_eq!(
        FactoryConfig::without_file().harnesses,
        built_in_harnesses()
    );
}

/// A row of the rails table: its label, the line the file gains, and the
/// rails it gives or the (key, code) pairs that refuse it.
type RailsRow = (
    &'static str,
    &'static str,
    Result<Rails, Vec<(String, &'static str)>>,
);

/// The rails keys: what the rows of the table give, as `Rails` or as the
/// (key, code) pairs that refuse them.
#[test]
fn the_rails_keys_parse() {
    let minutes = |count: u64| Duration::from_secs(count * 60);
    let rails = |timeout: u64, runs: u32, backoff: u64| {
        Ok(Rails {
            run_timeout: minutes(timeout),
            max_runs: runs,
            rate_limit_backoff: minutes(backoff),
        })
    };
    let refused = |key: &'static str, code: &'static str| Err(vec![(key.to_owned(), code)]);
    // Each row is a line the file gains; a control row pins what stays as it
    // is.
    let table: Vec<RailsRow> = vec![
        ("absent keys (control)", "", rails(180, 15, 30)),
        (
            "run_timeout_minutes = 1",
            "run_timeout_minutes = 1\n",
            rails(1, 15, 30),
        ),
        (
            "run_timeout_minutes = 1440",
            "run_timeout_minutes = 1440\n",
            rails(1440, 15, 30),
        ),
        ("max_runs = 1", "max_runs = 1\n", rails(180, 1, 30)),
        ("max_runs = 1000", "max_runs = 1000\n", rails(180, 1000, 30)),
        (
            "rate_limit_backoff_minutes = 1",
            "rate_limit_backoff_minutes = 1\n",
            rails(180, 15, 1),
        ),
        (
            "rate_limit_backoff_minutes = 1440",
            "rate_limit_backoff_minutes = 1440\n",
            rails(180, 15, 1440),
        ),
        (
            "all three",
            "run_timeout_minutes = 5\nmax_runs = 6\nrate_limit_backoff_minutes = 7\n",
            rails(5, 6, 7),
        ),
        (
            "a zero timeout",
            "run_timeout_minutes = 0\n",
            refused("run_timeout_minutes", "out_of_range"),
        ),
        (
            "a timeout of 1441",
            "run_timeout_minutes = 1441\n",
            refused("run_timeout_minutes", "out_of_range"),
        ),
        (
            "a negative timeout",
            "run_timeout_minutes = -1\n",
            refused("run_timeout_minutes", "out_of_range"),
        ),
        (
            "zero runs",
            "max_runs = 0\n",
            refused("max_runs", "out_of_range"),
        ),
        (
            "1001 runs",
            "max_runs = 1001\n",
            refused("max_runs", "out_of_range"),
        ),
        (
            "a zero backoff",
            "rate_limit_backoff_minutes = 0\n",
            refused("rate_limit_backoff_minutes", "out_of_range"),
        ),
        (
            "a backoff of 1441",
            "rate_limit_backoff_minutes = 1441\n",
            refused("rate_limit_backoff_minutes", "out_of_range"),
        ),
        (
            "a string timeout",
            "run_timeout_minutes = \"180\"\n",
            refused("run_timeout_minutes", "wrong_type"),
        ),
        (
            "a float timeout",
            "run_timeout_minutes = 1.5\n",
            refused("run_timeout_minutes", "wrong_type"),
        ),
        (
            "a string max_runs",
            "max_runs = \"15\"\n",
            refused("max_runs", "wrong_type"),
        ),
        (
            "a float max_runs",
            "max_runs = 15.0\n",
            refused("max_runs", "wrong_type"),
        ),
        (
            "a string backoff",
            "rate_limit_backoff_minutes = \"30\"\n",
            refused("rate_limit_backoff_minutes", "wrong_type"),
        ),
        (
            "a float backoff",
            "rate_limit_backoff_minutes = 30.5\n",
            refused("rate_limit_backoff_minutes", "wrong_type"),
        ),
    ];
    let mut wrong = Vec::new();
    for (row, line, expected) in table {
        let text = format!("{line}{OPERATOR}{REPOSITORY}");
        let got = match parse_factory_config(&text) {
            Ok(config) => Ok(config.rails),
            Err(problems) => Err(pairs(&problems)),
        };
        if got != expected {
            wrong.push(format!("{row}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each rails key is one commented example line of the template, which is a
/// line of a valid file once uncommented.
#[test]
fn the_template_names_the_rails_keys() {
    let mut wrong = Vec::new();
    for key in [
        "run_timeout_minutes",
        "max_runs",
        "rate_limit_backoff_minutes",
    ] {
        let examples: Vec<&str> = CONFIG_TEMPLATE
            .lines()
            .filter(|line| {
                line.strip_prefix("# ")
                    .is_some_and(|rest| rest.starts_with(&format!("{key} = ")))
            })
            .collect();
        let mentions = CONFIG_TEMPLATE.matches(key).count();
        if examples.len() != 1 || mentions != 1 {
            wrong.push(format!("{key}: {examples:?}, {mentions} mentions"));
            continue;
        }
        let line = examples[0].strip_prefix("# ").unwrap();
        let text = format!("{line}\n{OPERATOR}{REPOSITORY}");
        if parse_factory_config(&text).is_err() {
            wrong.push(format!("{key}: {line:?} does not parse"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// One row per parse-level code with the key it names, and the order.
#[test]
fn every_problem_is_reported() {
    let rows: Vec<Row> = vec![
        (
            "not_toml",
            "operator = [".to_owned(),
            vec![("factory.toml", "not_toml")],
        ),
        (
            "an unknown key at the top",
            format!("colour = \"red\"\n{OPERATOR}{REPOSITORY}"),
            vec![("colour", "unknown_key")],
        ),
        (
            "an unknown key in a repository",
            format!("{OPERATOR}{REPOSITORY}nmae = \"x\"\n"),
            vec![("repository[0].nmae", "unknown_key")],
        ),
        (
            "an unknown key in an agent",
            format!("{OPERATOR}{REPOSITORY}[agents.x]\nworkers = [\"Ada\"]\ncount = 2\n"),
            vec![("agents.x.count", "unknown_key")],
        ),
        (
            "a missing operator",
            REPOSITORY.to_owned(),
            vec![("operator", "missing_key")],
        ),
        (
            "a missing repository",
            OPERATOR.to_owned(),
            vec![("repository", "missing_key")],
        ),
        (
            "a missing url and name",
            format!("{OPERATOR}[[repository]]\n"),
            vec![
                ("repository[0].name", "missing_key"),
                ("repository[0].url", "missing_key"),
            ],
        ),
        (
            "a missing workers",
            format!("{OPERATOR}{REPOSITORY}[agents.x]\n"),
            vec![("agents.x.workers", "missing_key")],
        ),
        (
            "a string interval",
            format!("poll_interval_seconds = \"300\"\n{OPERATOR}{REPOSITORY}"),
            vec![("poll_interval_seconds", "wrong_type")],
        ),
        (
            "a number operator",
            format!("operator = 5\n{REPOSITORY}"),
            vec![("operator", "wrong_type")],
        ),
        (
            "a string notify",
            format!("notify = \"x\"\n{OPERATOR}{REPOSITORY}"),
            vec![("notify", "wrong_type")],
        ),
        (
            "a number in notify",
            format!("notify = [\"x\", 1]\n{OPERATOR}{REPOSITORY}"),
            vec![("notify[1]", "wrong_type")],
        ),
        (
            "a string workers",
            format!("{OPERATOR}{REPOSITORY}[agents.x]\nworkers = \"Ada\"\n"),
            vec![("agents.x.workers", "wrong_type")],
        ),
        (
            "a repository that is not a table",
            format!("{OPERATOR}repository = [1]\n"),
            vec![("repository[0]", "wrong_type")],
        ),
        (
            "an agent that is not a table",
            format!("{OPERATOR}{REPOSITORY}\n[agents]\nx = 1\n"),
            vec![("agents.x", "wrong_type")],
        ),
        (
            "an operator without an address",
            format!("operator = \"Ada\"\n{REPOSITORY}"),
            vec![("operator", "invalid_operator")],
        ),
        (
            "an operator at a factory address",
            format!("operator = \"Ada <a@MANYHANDS.invalid>\"\n{REPOSITORY}"),
            vec![("operator", "factory_identity")],
        ),
        (
            "an empty notify",
            format!("notify = []\n{OPERATOR}{REPOSITORY}"),
            vec![("notify", "invalid_command")],
        ),
        (
            "a notify whose command is empty",
            format!("notify = [\"\"]\n{OPERATOR}{REPOSITORY}"),
            vec![("notify", "invalid_command")],
        ),
        (
            "a later empty argument is allowed",
            format!("notify = [\"x\", \"\"]\n{OPERATOR}{REPOSITORY}"),
            vec![],
        ),
        (
            "59 seconds",
            format!("poll_interval_seconds = 59\n{OPERATOR}{REPOSITORY}"),
            vec![("poll_interval_seconds", "out_of_range")],
        ),
        (
            "86,401 seconds",
            format!("poll_interval_seconds = 86401\n{OPERATOR}{REPOSITORY}"),
            vec![("poll_interval_seconds", "out_of_range")],
        ),
        (
            "a negative interval",
            format!("poll_interval_seconds = -60\n{OPERATOR}{REPOSITORY}"),
            vec![("poll_interval_seconds", "out_of_range")],
        ),
        (
            "60 seconds",
            format!("poll_interval_seconds = 60\n{OPERATOR}{REPOSITORY}"),
            vec![],
        ),
        (
            "86,400 seconds",
            format!("poll_interval_seconds = 86400\n{OPERATOR}{REPOSITORY}"),
            vec![],
        ),
        (
            "a repository name with a capital",
            format!("{OPERATOR}[[repository]]\nname = \"Docs\"\nurl = \"host:o/r\"\n"),
            vec![("repository[0].name", "invalid_name")],
        ),
        (
            "an agent name that starts with a digit",
            format!("{OPERATOR}{REPOSITORY}[agents.9x]\nworkers = [\"Ada\"]\n"),
            vec![("agents.9x", "invalid_name")],
        ),
        (
            "a repository's path of an existing clone",
            format!("{OPERATOR}{REPOSITORY}path = \"/home/ada/hub\"\n"),
            vec![],
        ),
        (
            "a repository's path that is relative or climbs",
            format!(
                "{OPERATOR}{REPOSITORY}path = \"hub\"\n[[repository]]\nname = \"two\"\nurl = \"host:o/two\"\npath = \"/a/../b\"\n"
            ),
            vec![
                ("repository[0].path", "invalid_sandbox_path"),
                ("repository[1].path", "invalid_sandbox_path"),
            ],
        ),
        (
            "an https URL",
            format!(
                "{OPERATOR}[[repository]]\nname = \"hub\"\nurl = \"https://example.com/org/hub\"\n"
            ),
            vec![("repository[0].url", "invalid_url")],
        ),
        (
            "two repositories of one name",
            format!(
                "{OPERATOR}{REPOSITORY}[[repository]]\nname = \"hub\"\nurl = \"host:o/other\"\n"
            ),
            vec![("repository[1].name", "duplicate_name")],
        ),
        (
            "one URL in ssh:// and scp forms",
            format!(
                "{OPERATOR}{REPOSITORY}[[repository]]\nname = \"other\"\nurl = \"ssh://git@example.com/org/hub\"\n"
            ),
            vec![("repository[1].url", "duplicate_url")],
        ),
        (
            "a repeated name whose first holder has an invalid URL",
            format!(
                "{OPERATOR}[[repository]]\nname = \"hub\"\nurl = \"https://example.com/org/hub\"\n[[repository]]\nname = \"hub\"\nurl = \"host:o/other\"\n"
            ),
            vec![
                ("repository[0].url", "invalid_url"),
                ("repository[1].name", "duplicate_name"),
            ],
        ),
        (
            "a repeated URL whose first holder has a misspelt key",
            format!(
                "{OPERATOR}[[repository]]\nname = \"hub\"\nnmae = \"x\"\nurl = \"git@example.com:org/hub.git\"\n[[repository]]\nname = \"other\"\nurl = \"ssh://git@example.com/org/hub\"\n"
            ),
            vec![
                ("repository[0].nmae", "unknown_key"),
                ("repository[1].url", "duplicate_url"),
            ],
        ),
        (
            "an empty repository list",
            format!("{OPERATOR}repository = []\n"),
            vec![("repository", "empty_list")],
        ),
        (
            "an empty workers list",
            format!("{OPERATOR}{REPOSITORY}[agents.x]\nworkers = []\n"),
            vec![("agents.x.workers", "empty_list")],
        ),
        (
            "three problems in file order",
            concat!(
                "operator = \"Ada\"\n",
                "poll_interval_seconds = 5\n",
                "[[repository]]\n",
                "name = \"hub\"\n",
                "url = \"https://example.com/x\"\n",
            )
            .to_owned(),
            vec![
                ("operator", "invalid_operator"),
                ("poll_interval_seconds", "out_of_range"),
                ("repository[0].url", "invalid_url"),
            ],
        ),
        (
            "problems in a file order that is not the keys' order",
            concat!(
                "poll_interval_seconds = 5\n",
                "colour = \"red\"\n",
                "operator = \"Ada\"\n",
                "[[repository]]\n",
                "name = \"Hub\"\n",
                "url = \"host:o/r\"\n",
                "[agents.x]\n",
                "workers = []\n",
            )
            .to_owned(),
            vec![
                ("poll_interval_seconds", "out_of_range"),
                ("colour", "unknown_key"),
                ("operator", "invalid_operator"),
                ("repository[0].name", "invalid_name"),
                ("agents.x.workers", "empty_list"),
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (label, text, expected) in rows {
        let expected: Vec<(String, &str)> = expected
            .into_iter()
            .map(|(key, code)| (key.to_owned(), code))
            .collect();
        let actual = problems_of(&text);
        if actual != expected {
            wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What a worker may be called, alone and across agents.
#[test]
fn worker_names() {
    let long_enough = "a".repeat(64);
    let too_long = "a".repeat(65);
    let rows: [(&str, bool); 15] = [
        ("Ada", true),
        ("Grace Hopper", true),
        ("opus5.5-1", true),
        ("Seven of Nine", true),
        ("R2_D2", true),
        (long_enough.as_str(), true),
        ("", false),
        ("1ada", false),
        ("Miles O'Brien", false),
        ("Ada ", false),
        ("Ada Jr.", false),
        ("Ada\t", false),
        ("Zo\u{eb}", false),
        (too_long.as_str(), false),
        (" Ada", false),
    ];
    let mut wrong = Vec::new();
    for (name, expected) in rows {
        if valid_worker_name(name) != expected {
            wrong.push(format!("{name:?}: expected {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    let agents = |body: &str| format!("{OPERATOR}{REPOSITORY}{body}");
    let rows: Vec<Row> = vec![
        (
            "the dispatcher's name",
            agents("[agents.x]\nworkers = [\"Manyhands Factory\"]\n"),
            vec![("agents.x.workers[0]", "dispatcher_name")],
        ),
        (
            "the dispatcher's name in lower case",
            agents("[agents.x]\nworkers = [\"Ada\", \"manyhands factory\"]\n"),
            vec![("agents.x.workers[1]", "dispatcher_name")],
        ),
        (
            "a name that is not valid",
            agents("[agents.x]\nworkers = [\"Zo\u{eb}\"]\n"),
            vec![("agents.x.workers[0]", "invalid_worker_name")],
        ),
        (
            "one worker in two agents, in another case",
            agents("[agents.x]\nworkers = [\"Ada\"]\n[agents.y]\nworkers = [\"ada\"]\n"),
            vec![("agents.y.workers[0]", "duplicate_worker")],
        ),
        (
            "one worker twice in an agent",
            agents("[agents.x]\nworkers = [\"Ada\", \"Grace\", \"Ada\"]\n"),
            vec![("agents.x.workers[2]", "duplicate_worker")],
        ),
        (
            "a number among the workers",
            agents("[agents.x]\nworkers = [\"Ada\", 1]\n"),
            vec![("agents.x.workers[1]", "wrong_type")],
        ),
    ];
    let mut wrong = Vec::new();
    for (label, text, expected) in rows {
        let expected: Vec<(String, &str)> = expected
            .into_iter()
            .map(|(key, code)| (key.to_owned(), code))
            .collect();
        let actual = problems_of(&text);
        if actual != expected {
            wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What reading `factory.toml` makes of the file, a link, a folder, a FIFO,
/// a file too large and one that is not text.
#[test]
fn reading_the_file() {
    let valid = format!("{OPERATOR}{REPOSITORY}");
    let file_problem = |code: &'static str| vec![(CONFIG_FILE.to_owned(), code)];
    let read = |directory: &TempDir| match read_factory_config(directory.path()) {
        Ok(_) => Vec::new(),
        Err(problems) => pairs(&problems),
    };
    let mut wrong = Vec::new();
    let mut check = |label: &str,
                     actual: Vec<(String, &'static str)>,
                     expected: Vec<(String, &'static str)>| {
        if actual != expected {
            wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
        }
    };

    let directory = TempDir::new().unwrap();
    check("absent", read(&directory), file_problem("missing_file"));

    let directory = TempDir::new().unwrap();
    std::fs::write(directory.path().join(CONFIG_FILE), &valid).unwrap();
    check("a valid file", read(&directory), Vec::new());
    assert_eq!(
        read_factory_config(directory.path())
            .expect("valid")
            .repositories
            .len(),
        1
    );

    let directory = TempDir::new().unwrap();
    std::fs::create_dir(directory.path().join(CONFIG_FILE)).unwrap();
    check("a folder", read(&directory), file_problem("not_regular"));

    #[cfg(unix)]
    {
        let directory = TempDir::new().unwrap();
        std::fs::write(directory.path().join("real.toml"), &valid).unwrap();
        std::os::unix::fs::symlink("real.toml", directory.path().join(CONFIG_FILE)).unwrap();
        check(
            "a symbolic link",
            read(&directory),
            file_problem("not_regular"),
        );

        let directory = TempDir::new().unwrap();
        let status = std::process::Command::new("mkfifo")
            .arg(directory.path().join(CONFIG_FILE))
            .status()
            .expect("mkfifo runs");
        assert!(status.success());
        check("a FIFO", read(&directory), file_problem("not_regular"));
    }

    // The limit is 64 KiB: one byte over is too large, the limit itself is not.
    let padded = |length: usize| {
        let mut text = valid.clone();
        text.push('#');
        text.push_str(&" ".repeat(length - text.len()));
        text
    };
    let directory = TempDir::new().unwrap();
    std::fs::write(directory.path().join(CONFIG_FILE), padded(64 * 1024 + 1)).unwrap();
    check(
        "64 KiB and a byte",
        read(&directory),
        file_problem("too_large"),
    );

    let directory = TempDir::new().unwrap();
    std::fs::write(directory.path().join(CONFIG_FILE), padded(64 * 1024)).unwrap();
    check("64 KiB", read(&directory), Vec::new());

    let directory = TempDir::new().unwrap();
    std::fs::write(
        directory.path().join(CONFIG_FILE),
        b"operator = \"\xff\xfe\"\n",
    )
    .unwrap();
    check("not UTF-8", read(&directory), file_problem("not_utf8"));

    let directory = TempDir::new().unwrap();
    std::fs::write(directory.path().join(CONFIG_FILE), "operator = [").unwrap();
    check("not TOML", read(&directory), file_problem("not_toml"));

    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn own(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

/// A custom harness: what a `[harness.<name>]` table with these two keys and
/// no other makes.
fn spec(name: &str, command: &[&str], model_args: &[&str]) -> HarnessSpec {
    HarnessSpec {
        name: name.to_owned(),
        command: own(command),
        model_args: own(model_args),
        model_after: 1,
        environment: Vec::new(),
        login: None,
        rate_limit_patterns: Vec::new(),
        login_refused_patterns: Vec::new(),
        error_event: None,
        home_sources: Vec::new(),
        rewrite: Vec::new(),
        own_folders: Vec::new(),
        credential_files: Vec::new(),
        cleared_caches: Vec::new(),
    }
}

/// A file with `top` among its top-level keys and `tables` after them.
fn file(top: &str, tables: &str) -> String {
    format!("{OPERATOR}{top}{REPOSITORY}{tables}")
}

/// The harnesses a file gives: the three built-ins, then the `customs`.
fn with_built_ins(customs: Vec<HarnessSpec>) -> Vec<HarnessSpec> {
    let mut harnesses = built_in_harnesses().to_vec();
    harnesses.extend(customs);
    harnesses
}

/// The built-ins with `change` made to the one named `name`, then `customs`.
fn adjusted(name: &str, change: impl FnOnce(&mut HarnessSpec)) -> Vec<HarnessSpec> {
    let mut harnesses = with_built_ins(Vec::new());
    change(
        harnesses
            .iter_mut()
            .find(|harness| harness.name == name)
            .expect("a built-in"),
    );
    harnesses
}

/// What a file that parses gives of this Cycle's keys.
type Keys = (Vec<HarnessSpec>, Vec<&'static str>, bool);

/// What the parse of `harnesses_and_sandbox_paths`' rows is: the problems, or
/// the keys.
enum Outcome {
    Problems(Vec<(&'static str, &'static str)>),
    Keys(Keys),
}

fn outcome(text: &str) -> String {
    match parse_factory_config(text) {
        Ok(config) => format!(
            "{:?}",
            (
                config.harnesses,
                config
                    .sandbox_paths
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect::<Vec<_>>(),
                config.nix_daemon
            )
        ),
        Err(problems) => format!("{:?}", pairs(&problems)),
    }
}

fn expected_outcome(expected: &Outcome) -> String {
    match expected {
        Outcome::Problems(problems) => {
            let owned: Vec<(String, &str)> = problems
                .iter()
                .map(|(key, code)| ((*key).to_owned(), *code))
                .collect();
            format!("{owned:?}")
        }
        Outcome::Keys((harnesses, paths, daemon)) => {
            let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
            format!("{:?}", (harnesses, paths, daemon))
        }
    }
}

/// `[harness.*]`, `sandbox_paths` and `nix_daemon` at parse time (K-11), and
/// `refuse_sandbox_paths` against a machine laid out in a temporary folder.
#[test]
fn harnesses_and_sandbox_paths() {
    use Outcome::{Keys, Problems};
    let tool = "[harness.tool]\ncommand = [\"tool\", \"--dir={worktree}\", \"{prompt}\"]\n";
    let rows: Vec<(&str, String, Outcome)> = vec![
        (
            "a harness with a model",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"--dir={worktree}\", \"{prompt}\"]\nmodel_args = [\"--model\", \"{model}\"]\n\n[harness.other-1]\ncommand = [\"/opt/x/other\", \"{prompt}\"]\n",
            ),
            Keys((
                with_built_ins(vec![
                    spec(
                        "tool",
                        &["tool", "--dir={worktree}", "{prompt}"],
                        &["--model", "{model}"],
                    ),
                    spec("other-1", &["/opt/x/other", "{prompt}"], &[]),
                ]),
                vec![],
                false,
            )),
        ),
        (
            "an empty model_args, a path and the daemon",
            file(
                "sandbox_paths = [\"/opt/toolchains\", \"/srv/a b/c\"]\nnix_daemon = true\n",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nmodel_args = []\n",
            ),
            Keys((
                with_built_ins(vec![spec("tool", &["tool", "{prompt}"], &[])]),
                vec!["/opt/toolchains", "/srv/a b/c"],
                true,
            )),
        ),
        (
            "an empty sandbox_paths",
            file("sandbox_paths = []\nnix_daemon = false\n", ""),
            Keys((with_built_ins(vec![]), vec![], false)),
        ),
        (
            "harness is not a table",
            file("harness = 1\n", ""),
            Problems(vec![("harness", "wrong_type")]),
        ),
        (
            "a harness that is not a table",
            file("", "[harness]\ntool = 1\n"),
            Problems(vec![("harness.tool", "wrong_type")]),
        ),
        (
            "a name that does not match",
            file(
                "",
                "[harness.Bad_Name]\ncommand = [\"tool\", \"{prompt}\"]\n",
            ),
            Problems(vec![("harness.Bad_Name", "invalid_name")]),
        ),
        (
            "no command",
            file("", "[harness.tool]\nmodel_args = [\"{model}\"]\n"),
            Problems(vec![("harness.tool.command", "missing_key")]),
        ),
        (
            "a command that is not a list",
            file("", "[harness.tool]\ncommand = \"tool {prompt}\"\n"),
            Problems(vec![("harness.tool.command", "wrong_type")]),
        ),
        (
            "an argument that is not text",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", 1, \"{prompt}\"]\n",
            ),
            Problems(vec![("harness.tool.command[1]", "wrong_type")]),
        ),
        (
            "an empty command",
            file("", "[harness.tool]\ncommand = []\n"),
            Problems(vec![("harness.tool.command", "empty_list")]),
        ),
        (
            "an empty argument",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"\", \"{prompt}\"]\n",
            ),
            Problems(vec![("harness.tool.command[1]", "invalid_command")]),
        ),
        (
            "an empty program",
            file("", "[harness.tool]\ncommand = [\"\", \"{prompt}\"]\n"),
            Problems(vec![("harness.tool.command[0]", "invalid_command")]),
        ),
        (
            "a control character",
            file(
                "",
                "[harness.tool]\ncommand = [\"to\\tol\", \"{prompt}\", \"a\\u0000b\"]\n",
            ),
            Problems(vec![
                ("harness.tool.command[0]", "invalid_command"),
                ("harness.tool.command[2]", "invalid_command"),
            ]),
        ),
        (
            "a placeholder that is not known",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{nope}\", \"{prompt}\"]\n",
            ),
            Problems(vec![("harness.tool.command[1]", "invalid_command")]),
        ),
        (
            "{model} in command",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\", \"{model}\"]\n",
            ),
            Problems(vec![("harness.tool.command[2]", "invalid_command")]),
        ),
        (
            "no {prompt}",
            file("", "[harness.tool]\ncommand = [\"tool\", \"{worktree}\"]\n"),
            Problems(vec![("harness.tool.command", "invalid_command")]),
        ),
        (
            "a placeholder that is not closed",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\", \"{\"]\n",
            ),
            Problems(vec![("harness.tool.command[2]", "invalid_command")]),
        ),
        (
            "model_args that is not a list",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nmodel_args = \"--model\"\n",
            ),
            Problems(vec![("harness.tool.model_args", "wrong_type")]),
        ),
        (
            "a model_args argument that is not text",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nmodel_args = [true]\n",
            ),
            Problems(vec![("harness.tool.model_args[0]", "wrong_type")]),
        ),
        (
            "{prompt}, an empty argument and a control character in model_args",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nmodel_args = [\"{prompt}\", \"\", \"m\\n\"]\n",
            ),
            Problems(vec![
                ("harness.tool.model_args[0]", "invalid_command"),
                ("harness.tool.model_args[1]", "invalid_command"),
                ("harness.tool.model_args[2]", "invalid_command"),
            ]),
        ),
        (
            "{worktree} in model_args",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nmodel_args = [\"{worktree}\"]\n",
            ),
            Problems(vec![("harness.tool.model_args[0]", "invalid_command")]),
        ),
        (
            "another key",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\ncolour = 1\n",
            ),
            Problems(vec![("harness.tool.colour", "unknown_key")]),
        ),
        (
            "nix_daemon that is not a boolean",
            file("nix_daemon = \"yes\"\n", ""),
            Problems(vec![("nix_daemon", "wrong_type")]),
        ),
        (
            "sandbox_paths that is not a list",
            file("sandbox_paths = \"/opt\"\n", ""),
            Problems(vec![("sandbox_paths", "wrong_type")]),
        ),
        (
            "entries that are not valid paths",
            file(
                "sandbox_paths = [\"/opt/ok\", \"opt/x\", \"/a/../b\", \"/a/./b\", \"/a\\tb\", 3, \"\"]\n",
                "",
            ),
            Problems(vec![
                ("sandbox_paths[1]", "invalid_sandbox_path"),
                ("sandbox_paths[2]", "invalid_sandbox_path"),
                ("sandbox_paths[3]", "invalid_sandbox_path"),
                ("sandbox_paths[4]", "invalid_sandbox_path"),
                ("sandbox_paths[5]", "wrong_type"),
                ("sandbox_paths[6]", "invalid_sandbox_path"),
            ]),
        ),
        (
            "no table: the three built-ins",
            file("", ""),
            Keys((with_built_ins(vec![]), vec![], false)),
        ),
        (
            "a table adjusting a built-in replaces what it sets and keeps the rest, and the file's order puts it in the built-in's place",
            file(
                "",
                "[harness.mine]\ncommand = [\"mine\", \"{prompt}\"]\n\n[harness.codex]\nmodel_args = [\"--model\", \"{model}\"]\nrate_limit_patterns = [\"slow down\"]\nenvironment = { FOO = \"{home}/x\", EMPTY = \"\" }\nhome_sources = [\"~/.codex/skills\", \"/opt/x\"]\nrewrite = [\".codex/other.toml\"]\n",
            ),
            Keys((
                {
                    let mut harnesses = adjusted("codex", |codex| {
                        codex.model_args = own(&["--model", "{model}"]);
                        codex.rate_limit_patterns = own(&["slow down"]);
                        codex.environment = vec![
                            ("FOO".to_owned(), "{home}/x".to_owned()),
                            ("EMPTY".to_owned(), String::new()),
                        ];
                        codex.home_sources = own(&["~/.codex/skills", "/opt/x"]);
                        codex.rewrite = vec![PathBuf::from(".codex/other.toml")];
                    });
                    harnesses.push(spec("mine", &["mine", "{prompt}"], &[]));
                    harnesses
                },
                vec![],
                false,
            )),
        ),
        (
            "a built-in's command resets where the model goes, and its patterns keep its error event",
            file(
                "",
                "[harness.opencode]\ncommand = [\"oc\", \"x\", \"{prompt}\"]\n\n[harness.claude]\nrate_limit_patterns = []\n",
            ),
            Keys((
                {
                    let mut harnesses = adjusted("opencode", |opencode| {
                        opencode.command = own(&["oc", "x", "{prompt}"]);
                        opencode.model_after = 1;
                    });
                    harnesses[0].rate_limit_patterns = Vec::new();
                    assert_eq!(harnesses[0].error_event, Some(ErrorEvent::Claude));
                    harnesses
                },
                vec![],
                false,
            )),
        ),
        (
            "a built-in's table with an invalid command is not applied",
            file(
                "",
                "[harness.codex]\ncommand = [\"codex\", \"no prompt\"]\n",
            ),
            Problems(vec![("harness.codex.command", "invalid_command")]),
        ),
        (
            "a custom harness with every new key",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nenvironment = { TOOL_HOME = \"{home}/.tool\", _X9 = \"a{home}b{home}\" }\nrate_limit_patterns = [\"too many\\\\s+calls\", \"quota\"]\nlogin_refused_patterns = [\"not logged in\"]\nhome_sources = [\"~/.tool/skills\", \"/opt/tool\"]\nrewrite = [\".tool/a.json\", \".tool/b.json\"]\nlogin = { command = [\"tool\", \"login\", \"--device\"], files = [\".tool/auth.json\", \".tool/other/token\"] }\n",
            ),
            Keys((
                with_built_ins(vec![HarnessSpec {
                    environment: vec![
                        ("TOOL_HOME".to_owned(), "{home}/.tool".to_owned()),
                        ("_X9".to_owned(), "a{home}b{home}".to_owned()),
                    ],
                    rate_limit_patterns: own(&["too many\\s+calls", "quota"]),
                    login_refused_patterns: own(&["not logged in"]),
                    home_sources: own(&["~/.tool/skills", "/opt/tool"]),
                    rewrite: vec![PathBuf::from(".tool/a.json"), PathBuf::from(".tool/b.json")],
                    login: Some(Login::Shared {
                        command: own(&["tool", "login", "--device"]),
                        files: vec![
                            PathBuf::from(".tool/auth.json"),
                            PathBuf::from(".tool/other/token"),
                        ],
                        links: vec![
                            PathBuf::from(".tool/auth.json"),
                            PathBuf::from(".tool/other/token"),
                        ],
                    }),
                    ..spec("tool", &["tool", "{prompt}"], &[])
                }]),
                vec![],
                false,
            )),
        ),
        (
            "login in a built-in's table is an unknown key, whatever its value",
            file(
                "",
                "[harness.claude]\nlogin = { command = [\"x\"], files = [\"a\"] }\n\n[harness.codex]\nlogin = 1\n\n[harness.opencode]\ncolour = 1\n",
            ),
            Problems(vec![
                ("harness.claude.login", "unknown_key"),
                ("harness.codex.login", "unknown_key"),
                ("harness.opencode.colour", "unknown_key"),
            ]),
        ),
        (
            "environment names and values",
            file(
                "",
                concat!(
                    "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\n",
                    "[harness.tool.environment]\n",
                    "ok = \"1\"\n",
                    "\"1ST\" = \"1\"\n",
                    "\"A-B\" = \"1\"\n",
                    "PATH = \"1\"\n",
                    "LANG = \"1\"\n",
                    "HOME = \"1\"\n",
                    "TMPDIR = \"1\"\n",
                    "NO_COLOR = \"1\"\n",
                    "SSH_AUTH_SOCK = \"1\"\n",
                    "GH_TOKEN = \"1\"\n",
                    "TERM = \"1\"\n",
                    "MY_TOKEN = \"1\"\n",
                    "API_KEY = \"1\"\n",
                    "CLIENT_SECRET = \"1\"\n",
                    "DB_PASSWORD = \"1\"\n",
                    "TOKEN_COUNT = \"1\"\n",
                    "GOOD = \"a\\u0007b\"\n",
                    "BRACE = \"{prompt}\"\n",
                    "OPEN = \"{home\"\n",
                    "NUMBER = 1\n",
                    "FINE = \"{home}/x\"\n",
                ),
            ),
            Problems(vec![
                ("harness.tool.environment.ok", "invalid_variable"),
                ("harness.tool.environment.1ST", "invalid_variable"),
                ("harness.tool.environment.A-B", "invalid_variable"),
                ("harness.tool.environment.PATH", "invalid_variable"),
                ("harness.tool.environment.LANG", "invalid_variable"),
                ("harness.tool.environment.HOME", "invalid_variable"),
                ("harness.tool.environment.TMPDIR", "invalid_variable"),
                ("harness.tool.environment.NO_COLOR", "invalid_variable"),
                ("harness.tool.environment.SSH_AUTH_SOCK", "invalid_variable"),
                ("harness.tool.environment.GH_TOKEN", "invalid_variable"),
                ("harness.tool.environment.TERM", "invalid_variable"),
                ("harness.tool.environment.MY_TOKEN", "invalid_variable"),
                ("harness.tool.environment.API_KEY", "invalid_variable"),
                ("harness.tool.environment.CLIENT_SECRET", "invalid_variable"),
                ("harness.tool.environment.DB_PASSWORD", "invalid_variable"),
                ("harness.tool.environment.GOOD", "invalid_variable"),
                ("harness.tool.environment.BRACE", "invalid_variable"),
                ("harness.tool.environment.OPEN", "invalid_variable"),
                ("harness.tool.environment.NUMBER", "wrong_type"),
            ]),
        ),
        (
            "a built-in's login variable may not be set, and environment that is not a table",
            file(
                "",
                "[harness.claude]\nenvironment = { CLAUDE_CODE_OAUTH_TOKEN = \"x\", CLAUDE_CODE_OAUTH = \"x\" }\n\n[harness.codex]\nenvironment = [\"A\"]\n",
            ),
            Problems(vec![
                (
                    "harness.claude.environment.CLAUDE_CODE_OAUTH_TOKEN",
                    "invalid_variable",
                ),
                ("harness.codex.environment", "wrong_type"),
            ]),
        ),
        (
            "rate_limit_patterns that do not compile, are too long or are not strings",
            file(
                "",
                &format!(
                    "[harness.tool]\ncommand = [\"tool\", \"{{prompt}}\"]\nrate_limit_patterns = [\"(\", \"ok\", 3, \"{}\", \"[a-\", \"a{{2,1}}\"]\n\n[harness.other]\ncommand = [\"o\", \"{{prompt}}\"]\nrate_limit_patterns = \"ok\"\n",
                    "a".repeat(1025)
                ),
            ),
            Problems(vec![
                ("harness.tool.rate_limit_patterns[0]", "invalid_pattern"),
                ("harness.tool.rate_limit_patterns[2]", "wrong_type"),
                ("harness.tool.rate_limit_patterns[3]", "invalid_pattern"),
                ("harness.tool.rate_limit_patterns[4]", "invalid_pattern"),
                ("harness.tool.rate_limit_patterns[5]", "invalid_pattern"),
                ("harness.other.rate_limit_patterns", "wrong_type"),
            ]),
        ),
        (
            "login_refused_patterns are read as rate_limit_patterns are",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nlogin_refused_patterns = [\"(\", 3]\n\n[harness.other]\ncommand = [\"o\", \"{prompt}\"]\nlogin_refused_patterns = \"ok\"\n",
            ),
            Problems(vec![
                ("harness.tool.login_refused_patterns[0]", "invalid_pattern"),
                ("harness.tool.login_refused_patterns[1]", "wrong_type"),
                ("harness.other.login_refused_patterns", "wrong_type"),
            ]),
        ),
        (
            "32 patterns of 1 KiB are fine, 33 are too many",
            file(
                "",
                &format!(
                    "[harness.tool]\ncommand = [\"tool\", \"{{prompt}}\"]\nrate_limit_patterns = [{}]\n\n[harness.other]\ncommand = [\"o\", \"{{prompt}}\"]\nrate_limit_patterns = [{}]\n",
                    vec![format!("\"{}\"", "a".repeat(1024)); 32].join(", "),
                    vec!["\"a\""; 33].join(", "),
                ),
            ),
            Problems(vec![(
                "harness.other.rate_limit_patterns",
                "invalid_pattern",
            )]),
        ),
        (
            "home_sources that are not absolute or ~/, hold .., or are not strings",
            file(
                "",
                "[harness.tool]\ncommand = [\"tool\", \"{prompt}\"]\nhome_sources = [\"~/ok\", \"/ok\", \"rel/x\", \"~\", \"~other/x\", \"~/a/../b\", \"/a/..\", \"/a\\tb\", 1, \"\"]\n\n[harness.other]\ncommand = [\"o\", \"{prompt}\"]\nhome_sources = \"~/x\"\n",
            ),
            Problems(vec![
                ("harness.tool.home_sources[2]", "invalid_sandbox_path"),
                ("harness.tool.home_sources[3]", "invalid_sandbox_path"),
                ("harness.tool.home_sources[4]", "invalid_sandbox_path"),
                ("harness.tool.home_sources[5]", "invalid_sandbox_path"),
                ("harness.tool.home_sources[6]", "invalid_sandbox_path"),
                ("harness.tool.home_sources[7]", "invalid_sandbox_path"),
                ("harness.tool.home_sources[8]", "wrong_type"),
                ("harness.tool.home_sources[9]", "invalid_sandbox_path"),
                ("harness.other.home_sources", "wrong_type"),
            ]),
        ),
        (
            "rewrite entries that are absolute, hold .. or are not strings",
            file(
                "",
                "[harness.claude]\nrewrite = [\".a/b\", \"/a/b\", \"../x\", \"a/../x\", 2, \"\"]\n\n[harness.codex]\nrewrite = 1\n",
            ),
            Problems(vec![
                ("harness.claude.rewrite[1]", "invalid_sandbox_path"),
                ("harness.claude.rewrite[2]", "invalid_sandbox_path"),
                ("harness.claude.rewrite[3]", "invalid_sandbox_path"),
                ("harness.claude.rewrite[4]", "wrong_type"),
                ("harness.claude.rewrite[5]", "invalid_sandbox_path"),
                ("harness.codex.rewrite", "wrong_type"),
            ]),
        ),
        (
            "a custom harness's login: its command, its files and its keys",
            file(
                "",
                concat!(
                    "[harness.a]\ncommand = [\"a\", \"{prompt}\"]\nlogin = { command = [\"a\", \"{prompt}\"], files = [\"x\"] }\n",
                    "[harness.b]\ncommand = [\"b\", \"{prompt}\"]\nlogin = { command = [], files = [] }\n",
                    "[harness.c]\ncommand = [\"c\", \"{prompt}\"]\nlogin = { command = [\"c\", \"\"], files = [\"/abs\", \"../up\", \"ok/x.json\", \"other/x.json\", \"y\", 4] }\n",
                    "[harness.d]\ncommand = [\"d\", \"{prompt}\"]\nlogin = { files = [\"x\"], colour = 1 }\n",
                    "[harness.e]\ncommand = [\"e\", \"{prompt}\"]\nlogin = { command = [\"e\"] }\n",
                    "[harness.f]\ncommand = [\"f\", \"{prompt}\"]\nlogin = \"f login\"\n",
                    "[harness.g]\ncommand = [\"g\", \"{prompt}\"]\nlogin = { command = \"g\", files = \"x\" }\n",
                    "[harness.h]\ncommand = [\"h\", \"{prompt}\"]\nlogin = { command = [\"h\", \"{model}\"], files = [\"a/\", \"b\"] }\n",
                    "[harness.i]\ncommand = [\"i\", \"{prompt}\"]\nlogin = { command = [\"i\"], files = [\"auth.lock\", \"x/auth.lock\", \"auth.lock.json\", \"auth.lock\"] }\n",
                ),
            ),
            Problems(vec![
                ("harness.a.login.command[1]", "invalid_command"),
                ("harness.b.login.command", "empty_list"),
                ("harness.b.login.files", "empty_list"),
                ("harness.c.login.command[1]", "invalid_command"),
                ("harness.c.login.files[0]", "invalid_sandbox_path"),
                ("harness.c.login.files[1]", "invalid_sandbox_path"),
                ("harness.c.login.files[3]", "invalid_sandbox_path"),
                ("harness.c.login.files[5]", "wrong_type"),
                ("harness.d.login.colour", "unknown_key"),
                ("harness.d.login.command", "missing_key"),
                ("harness.e.login.files", "missing_key"),
                ("harness.f.login", "wrong_type"),
                ("harness.g.login.command", "wrong_type"),
                ("harness.g.login.files", "wrong_type"),
                ("harness.h.login.command[1]", "invalid_command"),
                ("harness.i.login.files[0]", "invalid_sandbox_path"),
                ("harness.i.login.files[1]", "invalid_sandbox_path"),
                ("harness.i.login.files[3]", "invalid_sandbox_path"),
            ]),
        ),
        (
            "the problems come in the file's order",
            file(
                "nix_daemon = 1\nsandbox_paths = [\"x\"]\n",
                &format!("{tool}colour = 1\n"),
            ),
            Problems(vec![
                ("nix_daemon", "wrong_type"),
                ("sandbox_paths[0]", "invalid_sandbox_path"),
                ("harness.tool.colour", "unknown_key"),
            ]),
        ),
    ];
    let mut wrong = Vec::new();
    for (label, text, expected) in &rows {
        let (actual, expected) = (outcome(text), expected_outcome(expected));
        if actual != expected {
            wrong.push(format!("{label}:\n  got  {actual}\n  want {expected}"));
        }
    }
    #[cfg(unix)]
    refusals(&mut wrong);
    assert!(
        wrong.is_empty(),
        "{} wrong ({} parse rows, then the refusals): {wrong:#?}",
        wrong.len(),
        rows.len()
    );
}

/// A valid file whose `sandbox_paths` are `paths`.
#[cfg(unix)]
fn config_with_paths(paths: &[PathBuf]) -> FactoryConfig {
    let mut config = parse_factory_config(&file("", "")).expect("a valid file");
    config.sandbox_paths = paths.to_vec();
    config
}

/// The keys of the problems `result` holds, or the entries it allows.
#[cfg(unix)]
fn refused_keys(result: Result<Vec<PathBuf>, Vec<ConfigProblem>>) -> String {
    match result {
        Ok(allowed) => format!("allowed {allowed:?}"),
        Err(problems) => format!("{:?}", pairs(&problems)),
    }
}

/// The rows of `harnesses_and_sandbox_paths` that look at the machine: links
/// into refused places, the home and a folder under it, a folder the
/// operator's own tools give, and what does not exist.
#[cfg(unix)]
fn refusals(wrong: &mut Vec<String>) {
    use std::fs::{create_dir_all, write};
    use std::os::unix::fs::symlink;

    let base = TempDir::new().unwrap();
    let root = base.path().canonicalize().unwrap();
    let home = root.join("home");
    let factory = root.join("factory");
    let data = root.join("data");
    let tools = root.join("tools");
    for folder in [
        home.join(".ssh/sub"),
        home.join(".config/gh"),
        home.join(".claude"),
        home.join(".local"),
        home.join("work/tools"),
        home.join("work/.cargo"),
        factory.join("sub"),
        data.join("sub"),
        tools.clone(),
        root.join("run/user/1000"),
        root.join("nix/store"),
        root.join("nix/var/nix/daemon-socket"),
    ] {
        create_dir_all(folder).unwrap();
    }
    let socket_folder = root.join("nix/var/nix/daemon-socket");
    write(home.join(".claude.json"), "{}").unwrap();
    symlink(home.join(".ssh"), root.join("to-ssh")).unwrap();
    symlink(&factory, root.join("to-factory")).unwrap();
    symlink(&tools, root.join("to-tools")).unwrap();
    symlink(&home, root.join("to-home")).unwrap();
    symlink(home.join("work"), home.join("short")).unwrap();
    symlink(root.join("nowhere"), root.join("dangling")).unwrap();
    let roots = RefusedRoots {
        factory_directory: factory.clone(),
        home: home.clone(),
        data_directory: Some(data.clone()),
    };
    let system = [root.join("run").to_string_lossy().into_owned()];
    let system: Vec<&str> = system.iter().map(String::as_str).collect();

    // Each entry with what it must be: allowed (as its canonical path), or
    // refused. A missing one is skipped.
    let refused: Vec<(&str, PathBuf)> = vec![
        ("the folder that holds the home", root.clone()),
        ("the home", home.clone()),
        ("a link to the home", root.join("to-home")),
        ("the factory directory", factory.clone()),
        ("a folder in the factory directory", factory.join("sub")),
        ("a link to the factory directory", root.join("to-factory")),
        ("the data directory", data.clone()),
        ("a folder in the data directory", data.join("sub")),
        ("a credential folder", home.join(".ssh")),
        ("a folder in a credential folder", home.join(".ssh/sub")),
        ("a link to a credential folder", root.join("to-ssh")),
        ("a folder that holds one", home.join(".config")),
        ("one that holds one that is not there", home.join(".local")),
        ("a credential folder of a harness", home.join(".claude")),
        ("a credential file", home.join(".claude.json")),
        ("a system folder given", root.join("run")),
        ("a folder in one", root.join("run/user/1000")),
        (
            "a folder that holds the Nix daemon's socket",
            root.join("nix"),
        ),
        ("a second that holds it", root.join("nix/var")),
        ("the Nix daemon's socket folder", socket_folder.clone()),
    ];
    let allowed: Vec<(&str, PathBuf, PathBuf)> = vec![
        ("a folder beside the home", tools.clone(), tools.clone()),
        ("a link to it", root.join("to-tools"), tools.clone()),
        (
            "a folder under the home",
            home.join("work"),
            home.join("work"),
        ),
        (
            "a folder under that",
            home.join("work/tools"),
            home.join("work/tools"),
        ),
        (
            "a link under the home",
            home.join("short"),
            home.join("work"),
        ),
        (
            "a folder beside the Nix daemon's socket",
            root.join("nix/store"),
            root.join("nix/store"),
        ),
    ];
    let skipped = [root.join("missing"), root.join("dangling")];

    let mut all: Vec<PathBuf> = refused.iter().map(|(_, path)| path.clone()).collect();
    let first_allowed = all.len();
    all.extend(allowed.iter().map(|(_, path, _)| path.clone()));
    all.extend(skipped.iter().cloned());
    let want: Vec<(String, &str)> = (0..first_allowed)
        .map(|index| (format!("sandbox_paths[{index}]"), "invalid_sandbox_path"))
        .collect();
    let got = refused_keys(refuse_with(
        &config_with_paths(&all),
        &roots,
        &system,
        &socket_folder,
    ));
    if got != format!("{want:?}") {
        wrong.push(format!(
            "the refused entries:\n  got  {got}\n  want {want:?}"
        ));
    }
    // Without a refused entry among them, what is allowed is answered in
    // order, canonical, with the missing ones left out.
    let mut fine: Vec<PathBuf> = allowed.iter().map(|(_, path, _)| path.clone()).collect();
    fine.extend(skipped.iter().cloned());
    let canonical: Vec<PathBuf> = allowed.iter().map(|(_, _, found)| found.clone()).collect();
    let got = refused_keys(refuse_with(
        &config_with_paths(&fine),
        &roots,
        &system,
        &socket_folder,
    ));
    if got != format!("allowed {canonical:?}") {
        wrong.push(format!("the allowed entries: {got}, want {canonical:?}"));
    }
    // With `nix_daemon = true` the entries that hold the socket are allowed
    // (they reach it by design), and the credential folders still are not.
    let mut sharing = config_with_paths(&[
        root.join("nix"),
        root.join("nix/var"),
        socket_folder.clone(),
        home.join(".ssh"),
    ]);
    sharing.nix_daemon = true;
    let got = refused_keys(refuse_with(&sharing, &roots, &system, &socket_folder));
    let want = vec![("sandbox_paths[3]".to_owned(), "invalid_sandbox_path")];
    if got != format!("{want:?}") {
        wrong.push(format!(
            "with nix_daemon = true:\n  got  {got}\n  want {want:?}"
        ));
    }
    sharing.sandbox_paths.truncate(3);
    let got = refused_keys(refuse_with(&sharing, &roots, &system, &socket_folder));
    let want_allowed = vec![
        root.join("nix"),
        root.join("nix/var"),
        socket_folder.clone(),
    ];
    if got != format!("allowed {want_allowed:?}") {
        wrong.push(format!(
            "with nix_daemon = true, the Nix entries: {got}, want {want_allowed:?}"
        ));
    }
    // The roots may be given as links, and the data directory may be absent.
    let by_link = RefusedRoots {
        factory_directory: root.join("to-factory"),
        home: root.join("to-home"),
        data_directory: None,
    };
    let entries = [
        home.clone(),
        factory.join("sub"),
        data.clone(),
        tools.clone(),
    ];
    let got = refused_keys(refuse_with(
        &config_with_paths(&entries),
        &by_link,
        &system,
        &socket_folder,
    ));
    let want = vec![
        ("sandbox_paths[0]".to_owned(), "invalid_sandbox_path"),
        ("sandbox_paths[1]".to_owned(), "invalid_sandbox_path"),
    ];
    if got != format!("{want:?}") {
        wrong.push(format!(
            "the roots as links:\n  got  {got}\n  want {want:?}"
        ));
    }
    // The system's own folders and a link into one, with the real list. A
    // folder the machine lacks (a factory worker's sandbox has no `/sys`) is
    // left out by design, neither mounted nor refused, so only the ones that
    // exist are given and expected.
    #[cfg(target_os = "linux")]
    {
        symlink("/proc", root.join("to-proc")).unwrap();
        let entries: Vec<PathBuf> = ["/proc", "/proc/self", "/sys", "/dev", "/run", "/tmp", "/"]
            .iter()
            .map(PathBuf::from)
            .filter(|folder| folder.exists())
            .chain([root.join("to-proc")])
            .collect();
        let want: Vec<(String, &str)> = (0..entries.len())
            .map(|index| (format!("sandbox_paths[{index}]"), "invalid_sandbox_path"))
            .collect();
        let got = refused_keys(refuse_sandbox_paths(&config_with_paths(&entries), &roots));
        if got != format!("{want:?}") {
            wrong.push(format!(
                "the system folders:\n  got  {got}\n  want {want:?}"
            ));
        }
    }
}

/// `refuse_home_sources` against a machine laid out in a temporary folder
/// (K-4, R-38): what is refused as written and as resolved, what is left out
/// for not being there, and what is allowed with its resolved source and its
/// target in the home.
#[cfg(unix)]
#[test]
fn home_sources_are_refused() {
    use std::fs::{create_dir_all, write};
    use std::os::unix::fs::symlink;

    use super::HomeSource;
    use super::config::refuse_home_sources_with;

    /// What a row expects: the allowed sources, or the indexes refused.
    type Refusal = Result<Vec<HomeSource>, Vec<usize>>;

    let base = TempDir::new().unwrap();
    let root = base.path().canonicalize().unwrap();
    let home = root.join("home");
    let (factory, data) = (home.join("factory"), home.join("data"));
    let (outside, store) = (root.join("outside"), root.join("nix/store"));
    let socket = root.join("nix/var/nix/daemon-socket");
    let run = root.join("run");
    for folder in [
        home.join(".claude/agents/sub"),
        home.join(".claude/commands"),
        home.join(".agents/skills"),
        home.join(".codex"),
        home.join(".config/opencode/agents"),
        home.join(".ssh/sub"),
        home.join(".tool/a/b"),
        home.join("work/tools"),
        factory.join("sub"),
        data.clone(),
        outside.join("skills"),
        store.clone(),
        socket.clone(),
        run.join("x"),
    ] {
        create_dir_all(folder).unwrap();
    }
    for file in [
        home.join(".claude/.credentials.json"),
        home.join(".claude.json"),
        home.join(".claude/commands/x.md"),
        home.join(".codex/config.toml"),
        home.join(".tool/other"),
        store.join("abc"),
    ] {
        write(file, "x").unwrap();
    }
    let claude_links: Vec<(&str, PathBuf)> = vec![
        ("store-file", store.join("abc")),
        ("to-outside", outside.join("skills")),
        ("to-run", run.join("x")),
        ("to-factory", factory.clone()),
        ("to-ssh", home.join(".ssh")),
        ("skills", home.join(".claude")),
        ("to-credentials", home.join(".claude/.credentials.json")),
        ("to-socket", socket.clone()),
        ("to-home", home.clone()),
        ("dangling", root.join("nowhere")),
        #[cfg(target_os = "linux")]
        ("to-proc", PathBuf::from("/proc")),
    ];
    for (name, target) in &claude_links {
        symlink(target, home.join(".claude").join(name)).unwrap();
    }
    let roots = RefusedRoots {
        factory_directory: factory.clone(),
        home: home.clone(),
        data_directory: Some(data.clone()),
    };
    let system: Vec<String> = [run.to_string_lossy().into_owned()]
        .into_iter()
        .chain(["/proc", "/sys", "/dev"].map(str::to_owned))
        .collect();
    let system: Vec<&str> = system.iter().map(String::as_str).collect();

    let built_in = |index: usize, sources: &[&str]| {
        let mut harness = built_in_harnesses()[index].clone();
        harness.home_sources = own(sources);
        harness
    };
    let claude = |sources: &[&str]| built_in(0, sources);
    let codex = |sources: &[&str]| built_in(1, sources);
    let tool = |sources: &[&str]| {
        let mut harness = spec("tool", &["tool", "{prompt}"], &[]);
        harness.login = Some(Login::Shared {
            command: own(&["tool", "login"]),
            files: vec![PathBuf::from(".tool/auth.json")],
            links: vec![PathBuf::from(".tool/auth.json")],
        });
        harness.credential_files = vec![PathBuf::from(".tool/secret")];
        harness.home_sources = own(sources);
        harness
    };
    let allowed = |pairs: &[(PathBuf, &str)]| -> Refusal {
        Ok(pairs
            .iter()
            .map(|(source, target)| HomeSource {
                source: source.clone(),
                target: PathBuf::from(target),
            })
            .collect())
    };
    let refused = |indexes: &[usize]| -> Refusal { Err(indexes.to_vec()) };
    let outside_text = outside.join("skills").to_string_lossy().into_owned();
    let home_text = home.to_string_lossy().into_owned();
    let absolute_file = home
        .join(".claude/commands/x.md")
        .to_string_lossy()
        .into_owned();

    let rows: Vec<(&str, HarnessSpec, Refusal)> = vec![
        (
            "a built-in's own folder",
            claude(&["~/.claude/agents"]),
            allowed(&[(home.join(".claude/agents"), ".claude/agents")]),
        ),
        (
            "a file in it, written absolute",
            claude(&[&absolute_file]),
            allowed(&[(home.join(".claude/commands/x.md"), ".claude/commands/x.md")]),
        ),
        (
            "another built-in's own folder is not this one's",
            claude(&["~/.agents/skills"]),
            refused(&[0]),
        ),
        ("outside the home", claude(&[&outside_text]), refused(&[0])),
        ("the home, absolute", claude(&[&home_text]), refused(&[0])),
        ("the home, as ~/", claude(&["~/"]), refused(&[0])),
        (
            "~/.claude holds .credentials.json",
            claude(&["~/.claude"]),
            refused(&[0]),
        ),
        (
            "the credential file itself",
            claude(&["~/.claude/.credentials.json"]),
            refused(&[0]),
        ),
        (
            "a built-in's entry outside its own folders",
            claude(&["~/work/tools"]),
            refused(&[0]),
        ),
        (
            "its own credential path outside them",
            claude(&["~/.claude.json"]),
            refused(&[0]),
        ),
        (
            "a missing entry is left out",
            claude(&["~/.claude/absent", "~/.claude/agents"]),
            allowed(&[(home.join(".claude/agents"), ".claude/agents")]),
        ),
        (
            "a dangling link is left out",
            claude(&["~/.claude/dangling"]),
            allowed(&[]),
        ),
        (
            "a target outside the home, a Nix store file, is allowed",
            claude(&["~/.claude/store-file"]),
            allowed(&[(store.join("abc"), ".claude/store-file")]),
        ),
        (
            "a link to a folder beside the home",
            claude(&["~/.claude/to-outside"]),
            allowed(&[(outside.join("skills"), ".claude/to-outside")]),
        ),
        (
            "~/.claude/skills linking to ~/.claude",
            claude(&["~/.claude/skills"]),
            refused(&[0]),
        ),
        (
            "a link to the credential file",
            claude(&["~/.claude/to-credentials"]),
            refused(&[0]),
        ),
        (
            "a link to a system folder",
            claude(&["~/.claude/to-run"]),
            refused(&[0]),
        ),
        (
            "a link to the factory directory",
            claude(&["~/.claude/to-factory"]),
            refused(&[0]),
        ),
        (
            "a link to a credential folder that is not its own",
            claude(&["~/.claude/to-ssh"]),
            refused(&[0]),
        ),
        (
            "a link to the Nix daemon's folder",
            claude(&["~/.claude/to-socket"]),
            refused(&[0]),
        ),
        (
            "a link to the home",
            claude(&["~/.claude/to-home"]),
            refused(&[0]),
        ),
        (
            "overlapping entries are each refused, the others stay",
            claude(&[
                "~/.claude/agents",
                "~/.claude/commands",
                "~/.claude/agents/sub",
            ]),
            refused(&[0, 2]),
        ),
        (
            "the same entry twice",
            claude(&["~/.claude/commands", "~/.claude/commands"]),
            refused(&[0, 1]),
        ),
        (
            "problems are at the refused entries' indexes",
            claude(&["~/.claude/agents", "~/.ssh", "~/.claude/commands"]),
            refused(&[1]),
        ),
        (
            "a built-in's login link that is not there yet",
            codex(&["~/.codex/auth.lock"]),
            refused(&[0]),
        ),
        (
            "a built-in's login file",
            codex(&["~/.codex/auth.json"]),
            refused(&[0]),
        ),
        (
            "~/.codex holds its login",
            codex(&["~/.codex"]),
            refused(&[0]),
        ),
        (
            "~/.codex's other files",
            codex(&["~/.codex/config.toml", "~/.agents/skills"]),
            allowed(&[
                (home.join(".codex/config.toml"), ".codex/config.toml"),
                (home.join(".agents/skills"), ".agents/skills"),
            ]),
        ),
        (
            "a custom harness's login file, which does not exist yet",
            tool(&["~/.tool/auth.json"]),
            refused(&[0]),
        ),
        ("a folder that holds it", tool(&["~/.tool"]), refused(&[0])),
        (
            "its credential file",
            tool(&["~/.tool/secret"]),
            refused(&[0]),
        ),
        (
            "a neighbour of the login file",
            tool(&["~/.tool/other"]),
            allowed(&[(home.join(".tool/other"), ".tool/other")]),
        ),
        ("a credential folder", tool(&["~/.ssh"]), refused(&[0])),
        ("a folder in it", tool(&["~/.ssh/sub"]), refused(&[0])),
        (
            "another harness's folder",
            tool(&["~/.config/opencode/agents"]),
            refused(&[0]),
        ),
        (
            "a folder of the home",
            tool(&["~/work/tools"]),
            allowed(&[(home.join("work/tools"), "work/tools")]),
        ),
        ("the factory directory", tool(&["~/factory"]), refused(&[0])),
        ("a folder in it", tool(&["~/factory/sub"]), refused(&[0])),
        ("the data directory", tool(&["~/data"]), refused(&[0])),
        ("a relative entry", tool(&["work/tools"]), refused(&[0])),
        (
            "a parent component",
            tool(&["~/work/../.ssh"]),
            refused(&[0]),
        ),
        ("no entry", tool(&[]), allowed(&[])),
    ];
    #[cfg(target_os = "linux")]
    let rows = {
        let mut rows = rows;
        rows.push((
            "a link into /proc",
            claude(&["~/.claude/to-proc"]),
            refused(&[0]),
        ));
        rows
    };
    let mut wrong = Vec::new();
    for (label, harness, expected) in &rows {
        let got = refuse_home_sources_with(harness, &roots, &system, &socket).map_err(|problems| {
            problems
                .iter()
                .map(|problem| {
                    let prefix = format!("harness.{}.home_sources[", harness.name);
                    assert_eq!(problem.code, ConfigProblemCode::InvalidSandboxPath);
                    problem
                        .key
                        .strip_prefix(&prefix)
                        .and_then(|rest| rest.strip_suffix(']'))
                        .and_then(|index| index.parse::<usize>().ok())
                        .unwrap_or(usize::MAX)
                })
                .collect::<Vec<usize>>()
        });
        if got != *expected {
            wrong.push(format!("{label}:\n  got  {got:?}\n  want {expected:?}"));
        }
    }
    // A home whose `.claude` and `.codex` are links (a Stow tree), with the
    // credential files not there yet: a source that resolves into the linked
    // folder holds the place they will be, so it is refused, as the design's
    // own `~/.claude/skills` example needs.
    {
        let stowed = root.join("stowed-home");
        let (claude_real, codex_real) = (root.join("stow/claude"), root.join("stow/codex"));
        for folder in [
            stowed.join(".agents"),
            claude_real.join("agents"),
            codex_real.clone(),
        ] {
            create_dir_all(folder).unwrap();
        }
        symlink(&claude_real, stowed.join(".claude")).unwrap();
        symlink(&codex_real, stowed.join(".codex")).unwrap();
        symlink(&claude_real, claude_real.join("skills")).unwrap();
        symlink(&codex_real, stowed.join(".agents/to-codex")).unwrap();
        let stowed_roots = RefusedRoots {
            home: stowed,
            ..roots.clone()
        };
        let rows: Vec<(&str, HarnessSpec, Refusal)> = vec![
            (
                "~/.claude/skills links to the linked ~/.claude",
                claude(&["~/.claude/skills"]),
                refused(&[0]),
            ),
            (
                "a folder in the linked ~/.claude",
                claude(&["~/.claude/agents"]),
                allowed(&[(claude_real.join("agents"), ".claude/agents")]),
            ),
            (
                "a link to the linked ~/.codex, where auth.json will be",
                codex(&["~/.agents/to-codex"]),
                refused(&[0]),
            ),
        ];
        for (label, harness, expected) in &rows {
            let got = refuse_home_sources_with(harness, &stowed_roots, &system, &socket)
                .map_err(|problems| (0..problems.len()).collect::<Vec<usize>>());
            if got != *expected {
                wrong.push(format!(
                    "a stowed home, {label}:\n  got  {got:?}\n  want {expected:?}"
                ));
            }
        }
    }
    // A home that cannot be found refuses every entry.
    let unknown = RefusedRoots {
        home: PathBuf::new(),
        ..roots.clone()
    };
    let got = refuse_home_sources_with(
        &claude(&["~/.claude/agents", "/nonexistent/x"]),
        &unknown,
        &system,
        &socket,
    )
    .map_err(|problems| problems.len());
    if got != Err(2) {
        wrong.push(format!("an unknown home: {got:?}"));
    }
    assert!(
        wrong.is_empty(),
        "{} of {} rows wrong: {wrong:#?}",
        wrong.len(),
        rows.len() + 4
    );
}

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}

/// Expansion with and without a model and `model_args` (R-7): the command's
/// `{prompt}` and `{worktree}` in every argument, one pass, no shell.
#[test]
fn harness_commands_expand() {
    let worktree = Path::new("/work/tree");
    let with_model = spec(
        "tool",
        &["tool", "--dir={worktree}", "-p", "{prompt}"],
        &["--model", "{model}"],
    );
    let plain = spec("tool", &["tool", "{prompt}", "{worktree}", "{prompt}"], &[]);
    let joined = spec(
        "tool",
        &["tool", "-x", "{prompt}"],
        &["--model={model}", "-v"],
    );
    // A built-in's model flags belong to its subcommand (R-4).
    let after_a_subcommand = HarnessSpec {
        model_after: 2,
        ..spec(
            "tool",
            &["tool", "run", "-x", "{prompt}"],
            &["-m", "{model}"],
        )
    };
    let before_nothing = HarnessSpec {
        model_after: 0,
        ..spec("tool", &["tool", "{prompt}"], &["-m", "{model}"])
    };
    let past_the_end = HarnessSpec {
        model_after: 9,
        ..spec("tool", &["tool", "{prompt}"], &["-m", "{model}"])
    };
    type Row<'a> = (
        &'a str,
        &'a HarnessSpec,
        &'a str,
        Option<&'a str>,
        Vec<OsString>,
    );
    let rows: Vec<Row<'_>> = vec![
        (
            "model_after 2 puts the model after the subcommand",
            &after_a_subcommand,
            "go",
            Some("m-1"),
            os(&["tool", "run", "-m", "m-1", "-x", "go"]),
        ),
        (
            "model_after 2 with no model",
            &after_a_subcommand,
            "go",
            None,
            os(&["tool", "run", "-x", "go"]),
        ),
        (
            "a model_after of 0 still keeps the program first",
            &before_nothing,
            "go",
            Some("m-1"),
            os(&["tool", "-m", "m-1", "go"]),
        ),
        (
            "a model_after past the end puts the model last",
            &past_the_end,
            "go",
            Some("m-1"),
            os(&["tool", "go", "-m", "m-1"]),
        ),
        (
            "a model with model_args goes right after the program",
            &with_model,
            "Do it.",
            Some("opus"),
            os(&[
                "tool",
                "--model",
                "opus",
                "--dir=/work/tree",
                "-p",
                "Do it.",
            ]),
        ),
        (
            "no model passes no model_args",
            &with_model,
            "Do it.",
            None,
            os(&["tool", "--dir=/work/tree", "-p", "Do it."]),
        ),
        (
            "a model with no model_args is not passed",
            &plain,
            "Do it.",
            Some("opus"),
            os(&["tool", "Do it.", "/work/tree", "Do it."]),
        ),
        (
            "a model inside an argument, and a plain one",
            &joined,
            "go",
            Some("m-1"),
            os(&["tool", "--model=m-1", "-v", "-x", "go"]),
        ),
        (
            "a prompt holding placeholders and shell text stays one argument, as it is",
            &with_model,
            "a {worktree} {model} {prompt}; $(rm -rf /) \"q\"\n'x'",
            Some("{prompt}"),
            os(&[
                "tool",
                "--model",
                "{prompt}",
                "--dir=/work/tree",
                "-p",
                "a {worktree} {model} {prompt}; $(rm -rf /) \"q\"\n'x'",
            ]),
        ),
        (
            "an empty prompt is an empty argument",
            &plain,
            "",
            None,
            os(&["tool", "", "/work/tree", ""]),
        ),
    ];
    let mut wrong = Vec::new();
    for (label, harness, prompt, model, expected) in &rows {
        let got = harness.expand(prompt, worktree, *model);
        if got != *expected {
            wrong.push(format!("{label}:\n  got  {got:?}\n  want {expected:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} rows wrong: {wrong:#?}",
        wrong.len(),
        rows.len()
    );
}

/// Which harnesses this machine can run: a program that is a regular
/// executable file, as an absolute path or on `PATH`'s absolute entries, both
/// found at a path in a folder the sandbox mounts or an allowed entry and with
/// its links resolved there; the first copy the sandbox can see counts.
#[cfg(target_os = "linux")]
#[test]
fn runnable_harnesses_need_a_mounted_program() {
    use std::fs::{Permissions, create_dir_all, set_permissions, write};
    use std::os::unix::fs::{PermissionsExt, symlink};

    let base = TempDir::new().unwrap();
    let root = base.path().canonicalize().unwrap();
    let (mounted, outside) = (root.join("mounted"), root.join("outside"));
    let logins = root.join("logins");
    create_dir_all(&mounted).unwrap();
    create_dir_all(&outside).unwrap();
    create_dir_all(mounted.join("folder")).unwrap();
    let program = |directory: &Path, name: &str, mode: u32| {
        write(directory.join(name), "#!/bin/sh\n").unwrap();
        set_permissions(directory.join(name), Permissions::from_mode(mode)).unwrap();
    };
    program(&mounted, "inside", 0o755);
    program(&mounted, "plain", 0o644);
    program(&outside, "elsewhere", 0o755);
    program(&outside, "twin", 0o755);
    program(&mounted, "twin", 0o755);
    symlink(mounted.join("inside"), outside.join("points-in")).unwrap();
    symlink(outside.join("elsewhere"), mounted.join("points-out")).unwrap();
    symlink(&outside, mounted.join("through")).unwrap();
    let text = |path: &Path| path.to_string_lossy().into_owned();
    let search =
        std::env::join_paths([Path::new("relative/bin"), Path::new(""), &mounted, &outside])
            .unwrap();

    let programs: Vec<(&str, String, bool)> = vec![
        ("absolute, mounted", text(&mounted.join("inside")), true),
        ("absolute, outside", text(&outside.join("elsewhere")), false),
        ("on the path, mounted", "inside".to_owned(), true),
        ("on the path, outside", "elsewhere".to_owned(), false),
        (
            "on the path in two, the first is mounted",
            "twin".to_owned(),
            true,
        ),
        ("not executable", text(&mounted.join("plain")), false),
        ("a folder", text(&mounted.join("folder")), false),
        ("missing", text(&mounted.join("absent")), false),
        ("missing on the path", "absent".to_owned(), false),
        (
            "a link out of the mounted folder",
            text(&mounted.join("points-out")),
            false,
        ),
        (
            "a link into it, found at a path the sandbox lacks",
            text(&outside.join("points-in")),
            false,
        ),
        (
            "found in a mounted folder through a link to one that is not",
            text(&mounted.join("through").join("elsewhere")),
            false,
        ),
        ("relative with a slash", "mounted/inside".to_owned(), false),
        ("a system program by path", "/bin/sh".to_owned(), true),
        ("a system program on the path", "sh".to_owned(), false),
    ];
    let mut config = parse_factory_config(&file("", "")).expect("a valid file");
    config.harnesses = programs
        .iter()
        .enumerate()
        .map(|(index, (_, program, _))| spec(&format!("h{index}"), &[program, "{prompt}"], &[]))
        .collect();
    let got = runnable_harnesses(
        &config,
        std::slice::from_ref(&mounted),
        &search,
        &logins,
        &|_| true,
    );
    let mut wrong = Vec::new();
    for (index, (label, _, runnable)) in programs.iter().enumerate() {
        if got.contains(&format!("h{index}")) != *runnable {
            wrong.push(format!("{label}: expected runnable {runnable}"));
        }
    }
    // The system folders alone, and a path that is only system folders.
    let got = runnable_harnesses(
        &config,
        &[],
        &std::env::join_paths(["/bin"]).unwrap(),
        &logins,
        &|_| true,
    );
    let system: Vec<usize> = (0..programs.len())
        .filter(|index| got.contains(&format!("h{index}")))
        .collect();
    let last = programs.len() - 1;
    if system != [last - 1, last] {
        wrong.push(format!(
            "with no allowed entry and /bin on the path: {system:?}"
        ));
    }
    // A copy the sandbox cannot see, earlier on the path, does not hide one it
    // can see later; one it cannot see at all stays unrunnable.
    let mut config = parse_factory_config(&file("", "")).expect("a valid file");
    config.harnesses = vec![
        spec("shadowed", &["twin", "{prompt}"], &[]),
        spec("unseen", &["elsewhere", "{prompt}"], &[]),
    ];
    let early = std::env::join_paths([&outside, &mounted]).unwrap();
    let got = runnable_harnesses(
        &config,
        std::slice::from_ref(&mounted),
        &early,
        &logins,
        &|_| true,
    );
    if got.iter().map(String::as_str).collect::<Vec<_>>() != ["shadowed"] {
        wrong.push(format!("an unmounted copy first on the path: {got:?}"));
    }
    // The sources and the login (K-9): a harness is runnable when its
    // sources are allowed and its login, when it has one, is kept as a
    // regular, non-empty file under `logins/<harness>/` (a link, a folder, an
    // empty file and a missing one are not); a login's every file counts.
    let program = text(&mounted.join("inside"));
    let command = own(&["login"]);
    let kinds: [(&str, Login, &[&str]); 3] = [
        (
            "token",
            Login::Token {
                command: command.clone(),
                variable: "A_VARIABLE".to_owned(),
            },
            &["token"],
        ),
        (
            "shared",
            Login::Shared {
                command: command.clone(),
                files: vec![PathBuf::from(".tool/auth.json")],
                links: vec![PathBuf::from(".tool/auth.json")],
            },
            &["auth.json"],
        ),
        (
            "imported",
            Login::Imported {
                command: command.clone(),
                export: command.clone(),
                import: command.clone(),
            },
            &["auth.json"],
        ),
    ];
    write(root.join("a-secret"), "made-up").unwrap();
    let mut expected: Vec<(String, bool)> = Vec::new();
    let mut harnesses = Vec::new();
    let mut named = |name: String, login: Option<Login>, runnable: bool| {
        let mut harness = spec(&name, &[&program, "{prompt}"], &[]);
        harness.login = login;
        expected.push((name, runnable));
        harnesses.push(harness);
        harnesses.len() - 1
    };
    for (kind, login, files) in &kinds {
        for state in ["kept", "missing", "empty", "link", "folder"] {
            let name = format!("{kind}-{state}");
            named(name.clone(), Some(login.clone()), state == "kept");
            let folder = logins.join(&name);
            create_dir_all(&folder).unwrap();
            for file in *files {
                let at = folder.join(file);
                match state {
                    "kept" => write(&at, "made-up").unwrap(),
                    "empty" => write(&at, "").unwrap(),
                    "link" => symlink(root.join("a-secret"), &at).unwrap(),
                    "folder" => create_dir_all(&at).unwrap(),
                    _ => {}
                }
            }
        }
    }
    named("none".to_owned(), None, true);
    // A harness with sources the machine refuses is not runnable, kept login
    // or none.
    named("refused".to_owned(), None, false);
    let refused_kept = named("refused-kept".to_owned(), Some(kinds[0].1.clone()), false);
    create_dir_all(logins.join("refused-kept")).unwrap();
    write(logins.join("refused-kept/token"), "made-up").unwrap();
    // Every file of a shared login must be kept.
    let two = Login::Shared {
        command,
        files: vec![PathBuf::from(".a/one.json"), PathBuf::from(".a/two.json")],
        links: Vec::new(),
    };
    named("two-one".to_owned(), Some(two.clone()), false);
    named("two-both".to_owned(), Some(two), true);
    create_dir_all(logins.join("two-one")).unwrap();
    create_dir_all(logins.join("two-both")).unwrap();
    write(logins.join("two-one/one.json"), "made-up").unwrap();
    for file in ["one.json", "two.json"] {
        write(logins.join("two-both").join(file), "made-up").unwrap();
    }
    assert_eq!(harnesses[refused_kept].name, "refused-kept");
    let mut config = parse_factory_config(&file("", "")).expect("a valid file");
    config.harnesses = harnesses;
    let got = runnable_harnesses(
        &config,
        std::slice::from_ref(&mounted),
        &search,
        &logins,
        &|harness| !harness.name.starts_with("refused"),
    );
    for (name, runnable) in &expected {
        if got.contains(name) != *runnable {
            wrong.push(format!("{name}: expected runnable {runnable}"));
        }
    }
    // Where the login folder is not there at all, only a harness with no
    // login is runnable.
    let got = runnable_harnesses(
        &config,
        std::slice::from_ref(&mounted),
        &search,
        &root.join("no-logins"),
        &|_| true,
    );
    let want: Vec<&str> = vec!["none", "refused"];
    if got.iter().map(String::as_str).collect::<Vec<_>>() != want {
        wrong.push(format!("with no logins folder: {got:?}"));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The directory the factory was started from is the clone of each repository
/// that names no `path`; a file in which two repositories share a clone is
/// refused.
#[test]
fn a_repository_without_a_path_works_where_the_factory_started() {
    let started_in = Path::new("/home/ada/hub");
    let directory = Path::new("/factory");
    let mut one = FactoryConfig {
        repositories: vec![entry("hub", "host:o/hub")],
        ..parse_factory_config(&format!("{OPERATOR}{REPOSITORY}")).unwrap()
    };
    default_clone_to(&mut one, started_in);
    assert!(one.repositories[0].path_defaulted);
    assert_eq!(one.repositories[0].clone_path(directory), started_in);
    assert!(refuse_shared_clones(&one, directory).is_ok());

    let mut named = one.clone();
    named.repositories[0].path = Some("/elsewhere".into());
    named.repositories[0].path_defaulted = false;
    default_clone_to(&mut named, started_in);
    assert!(!named.repositories[0].path_defaulted);
    assert_eq!(
        named.repositories[0].clone_path(directory),
        Path::new("/elsewhere")
    );

    // The first repository keeps the start directory; the second, with its
    // own path, does not disturb it.
    let mut two = one.clone();
    two.repositories = vec![entry("a", "host:o/a"), entry("b", "host:o/b")];
    two.repositories[1].path = Some("/elsewhere".into());
    default_clone_to(&mut two, started_in);
    assert!(two.repositories[0].path_defaulted);
    assert!(!two.repositories[1].path_defaulted);
    assert_eq!(two.repositories[0].clone_path(directory), started_in);
    assert!(refuse_shared_clones(&two, directory).is_ok());

    // Two without a path would share the directory: refused, at the later one.
    let mut shared = two.clone();
    shared.repositories[1].path = None;
    default_clone_to(&mut shared, started_in);
    let problems = refuse_shared_clones(&shared, directory).unwrap_err();
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].key, "repository[1].path");
    assert_eq!(problems[0].code, ConfigProblemCode::InvalidSandboxPath);
}
