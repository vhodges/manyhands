use std::time::Duration;

use tempfile::TempDir;

use super::{
    AgentWorkers, CONFIG_FILE, CONFIG_TEMPLATE, ConfigProblem, FactoryConfig, Rails,
    RepositoryEntry, RepositoryUrl, parse_factory_config, read_factory_config, valid_worker_name,
};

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
