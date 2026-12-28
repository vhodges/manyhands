use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::harness::{RateLimit, built_in_harnesses};
use super::{ErrorEvent, HarnessSpec, Login};

fn own(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

fn os(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

fn claude() -> HarnessSpec {
    HarnessSpec {
        name: "claude".to_owned(),
        command: own(&[
            "claude",
            "-p",
            "{prompt}",
            "--permission-mode",
            "bypassPermissions",
            "--output-format",
            "stream-json",
            "--verbose",
        ]),
        model_args: own(&["--model", "{model}"]),
        model_after: 1,
        environment: vec![
            ("DISABLE_AUTOUPDATER".to_owned(), "1".to_owned()),
            (
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".to_owned(),
                "1".to_owned(),
            ),
        ],
        login: Some(Login::Token {
            command: own(&["claude", "setup-token"]),
            variable: "CLAUDE_CODE_OAUTH_TOKEN".to_owned(),
        }),
        rate_limit_patterns: own(&[
            "you['’]ve hit your \\S+ limit",
            "\\d+-hour limit reached",
            "usage limit reached",
            "request rejected \\(429\\)",
            "server is temporarily limiting requests",
        ]),
        login_refused_patterns: own(&[
            "invalid api key",
            "oauth token has expired",
            "authentication_error",
            "invalid authentication credentials",
            "please run /login",
            "\\b401\\b",
        ]),
        error_event: Some(ErrorEvent::Claude),
        home_sources: Vec::new(),
        rewrite: paths(&[
            ".claude/settings.json",
            ".claude/plugins/installed_plugins.json",
            ".claude/plugins/known_marketplaces.json",
        ]),
        own_folders: paths(&[".claude"]),
        credential_files: paths(&[".claude/.credentials.json"]),
        cleared_caches: Vec::new(),
    }
}

fn codex() -> HarnessSpec {
    HarnessSpec {
        name: "codex".to_owned(),
        command: own(&[
            "codex",
            "exec",
            "--json",
            "--dangerously-bypass-approvals-and-sandbox",
            "-c",
            "check_for_update_on_startup=false",
            "-c",
            "cli_auth_credentials_store=\"file\"",
            "-C",
            "{worktree}",
            "{prompt}",
        ]),
        model_args: own(&["-m", "{model}"]),
        model_after: 2,
        environment: Vec::new(),
        login: Some(Login::Shared {
            command: own(&[
                "codex",
                "login",
                "--device-auth",
                "-c",
                "cli_auth_credentials_store=\"file\"",
            ]),
            files: paths(&[".codex/auth.json"]),
            links: paths(&[".codex/auth.json", ".codex/auth.lock"]),
        }),
        rate_limit_patterns: own(&["you['’]ve hit your usage limit"]),
        login_refused_patterns: own(&[
            "\\b401\\b",
            "unauthorized",
            "(log|sign)[ -]?in again",
            "refresh token",
        ]),
        error_event: Some(ErrorEvent::Codex),
        home_sources: Vec::new(),
        rewrite: paths(&[".codex/config.toml"]),
        own_folders: paths(&[".codex", ".agents"]),
        credential_files: paths(&[".codex/auth.json"]),
        cleared_caches: Vec::new(),
    }
}

fn opencode() -> HarnessSpec {
    HarnessSpec {
        name: "opencode".to_owned(),
        command: own(&[
            "opencode",
            "run",
            "--standalone",
            "--auto",
            "--format",
            "json",
            "{prompt}",
        ]),
        model_args: own(&["-m", "{model}"]),
        model_after: 2,
        environment: Vec::new(),
        login: Some(Login::Imported {
            command: own(&["opencode", "--standalone", "auth", "login"]),
            export: own(&["opencode", "--standalone", "auth", "export"]),
            import: own(&["opencode", "--standalone", "auth", "import"]),
        }),
        rate_limit_patterns: own(&[
            "rate[ _-]?limit",
            "too many requests",
            "\\b429\\b",
            "you['’]ve hit your",
        ]),
        login_refused_patterns: own(&[
            "\\b401\\b",
            "unauthorized",
            "invalid api key",
            "^provider\\.auth$",
        ]),
        error_event: Some(ErrorEvent::OpenCode),
        home_sources: Vec::new(),
        rewrite: paths(&[
            ".config/opencode/opencode.json",
            ".config/opencode/opencode.jsonc",
        ]),
        own_folders: paths(&[".config/opencode"]),
        credential_files: Vec::new(),
        cleared_caches: paths(&["cache/xdg/opencode"]),
    }
}

/// K-2's table: each built-in's fields, the command each makes, each error
/// event read from the lines of its shape and only from those, and each set
/// of patterns matching its harness's messages inside its event and nothing
/// else.
#[test]
fn the_built_in_profiles() {
    let built_ins = built_in_harnesses();
    let mut wrong = Vec::new();
    for (got, want) in built_ins.iter().zip([claude(), codex(), opencode()]) {
        if *got != want {
            wrong.push(format!(
                "{}'s fields:\n  got  {got:?}\n  want {want:?}",
                want.name
            ));
        }
    }
    let names: Vec<&str> = built_ins.iter().map(|spec| spec.name.as_str()).collect();
    assert_eq!(names, ["claude", "codex", "opencode"]);

    // The commands, with and without a model: the model's place is the
    // profile's, not the program's.
    let tree = Path::new("/work/tree");
    let commands: Vec<(&str, &HarnessSpec, Option<&str>, Vec<OsString>)> = vec![
        (
            "claude with a model",
            &built_ins[0],
            Some("opus"),
            os(&[
                "claude",
                "--model",
                "opus",
                "-p",
                "go",
                "--permission-mode",
                "bypassPermissions",
                "--output-format",
                "stream-json",
                "--verbose",
            ]),
        ),
        (
            "codex with a model goes after exec",
            &built_ins[1],
            Some("gpt-x"),
            os(&[
                "codex",
                "exec",
                "-m",
                "gpt-x",
                "--json",
                "--dangerously-bypass-approvals-and-sandbox",
                "-c",
                "check_for_update_on_startup=false",
                "-c",
                "cli_auth_credentials_store=\"file\"",
                "-C",
                "/work/tree",
                "go",
            ]),
        ),
        (
            "codex without a model",
            &built_ins[1],
            None,
            os(&[
                "codex",
                "exec",
                "--json",
                "--dangerously-bypass-approvals-and-sandbox",
                "-c",
                "check_for_update_on_startup=false",
                "-c",
                "cli_auth_credentials_store=\"file\"",
                "-C",
                "/work/tree",
                "go",
            ]),
        ),
        (
            "opencode with a model goes after run",
            &built_ins[2],
            Some("p/m"),
            os(&[
                "opencode",
                "run",
                "-m",
                "p/m",
                "--standalone",
                "--auto",
                "--format",
                "json",
                "go",
            ]),
        ),
    ];
    for (label, spec, model, want) in &commands {
        let got = spec.expand("go", tree, *model);
        if got != *want {
            wrong.push(format!("{label}:\n  got  {got:?}\n  want {want:?}"));
        }
    }

    // The environment, with `{home}` filled.
    let mut with_home = claude();
    with_home.environment = vec![("TOOL_HOME".to_owned(), "{home}/.tool".to_owned())];
    let home = with_home.environment_for(Path::new("/run/home"));
    if home
        != [(
            OsString::from("TOOL_HOME"),
            OsString::from("/run/home/.tool"),
        )]
    {
        wrong.push(format!("environment_for: {home:?}"));
    }
    let plain = built_ins[0].environment_for(Path::new("/run/home"));
    if plain
        != [
            (OsString::from("DISABLE_AUTOUPDATER"), OsString::from("1")),
            (
                OsString::from("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"),
                OsString::from("1"),
            ),
        ]
    {
        wrong.push(format!("claude's environment: {plain:?}"));
    }

    // Each error event's lines. A row: the line, and what each of the three
    // events reads from it (`Some` for the one whose shape it is).
    let event_rows: Vec<(&str, &str, [Option<&str>; 3])> = vec![
        (
            "claude's result",
            r#"{"type":"result","subtype":"success","is_error":true,"result":"You've hit your session limit"}"#,
            [Some("You've hit your session limit"), None, None],
        ),
        (
            "claude's result, no error",
            r#"{"type":"result","is_error":false,"result":"done"}"#,
            [None, None, None],
        ),
        (
            "claude's result with the error flag a string",
            r#"{"type":"result","is_error":"true","result":"x"}"#,
            [None, None, None],
        ),
        (
            "claude's error result with no text",
            r#"{"type":"result","is_error":true}"#,
            [None, None, None],
        ),
        (
            "codex's error",
            r#"{"type":"error","message":"You’ve hit your usage limit."}"#,
            [None, Some("You\u{2019}ve hit your usage limit."), None],
        ),
        (
            "codex's failed turn",
            r#"{"type":"turn.failed","error":{"message":"You've hit your usage limit."}}"#,
            [None, Some("You've hit your usage limit."), None],
        ),
        (
            "codex's completed turn",
            r#"{"type":"turn.completed","usage":{}}"#,
            [None, None, None],
        ),
        (
            "opencode's error",
            r#"{"type":"error","timestamp":1,"error":{"name":"APIError","message":"429 Too Many Requests"}}"#,
            [None, None, Some("429 Too Many Requests")],
        ),
        (
            "an assistant message echoing a limit",
            r#"{"type":"assistant","message":"You've hit your session limit","is_error":true,"result":"You've hit your session limit"}"#,
            [None, None, None],
        ),
        (
            "a line that is not JSON",
            "You've hit your session limit",
            [None, None, None],
        ),
        ("a JSON array", r#"["error"]"#, [None, None, None]),
        ("a JSON string", r#""error""#, [None, None, None]),
        ("an empty line", "", [None, None, None]),
        (
            "a cut line",
            r#"{"type":"error","message":"You've hit"#,
            [None, None, None],
        ),
    ];
    let events = [ErrorEvent::Claude, ErrorEvent::Codex, ErrorEvent::OpenCode];
    for (label, line, want) in &event_rows {
        for (event, want) in events.iter().zip(want) {
            let got = event.message(line);
            if got.as_deref() != *want {
                wrong.push(format!("{event:?} on {label}: got {got:?}, want {want:?}"));
            }
        }
    }

    // The patterns: sample messages of each harness, inside its event.
    let claude_event = |message: &str| {
        serde_json::json!({"type": "result", "is_error": true, "result": message}).to_string()
    };
    let codex_error =
        |message: &str| serde_json::json!({"type": "error", "message": message}).to_string();
    let codex_failed = |message: &str| {
        serde_json::json!({"type": "turn.failed", "error": {"message": message}}).to_string()
    };
    let opencode_error = |message: &str| {
        serde_json::json!({"type": "error", "error": {"name": "APIError", "message": message}})
            .to_string()
    };
    let limits: [RateLimit; 3] = [
        RateLimit::new(&built_ins[0]).expect("claude's patterns compile"),
        RateLimit::new(&built_ins[1]).expect("codex's patterns compile"),
        RateLimit::new(&built_ins[2]).expect("opencode's patterns compile"),
    ];
    // A row: the label, the line, and whether each harness's rule matches it.
    let match_rows: Vec<(&str, String, [bool; 3])> = vec![
        (
            "claude's session limit",
            claude_event("You've hit your session limit · resets 3pm"),
            [true, false, false],
        ),
        (
            "claude's weekly limit, with the curly apostrophe",
            claude_event("You\u{2019}ve hit your weekly limit"),
            [true, false, false],
        ),
        (
            "claude's Opus limit",
            claude_event("You've hit your Opus limit"),
            [true, false, false],
        ),
        (
            "claude's five-hour limit",
            claude_event("5-hour limit reached ∙ resets 7pm"),
            [true, false, false],
        ),
        (
            "claude's usage limit, in capitals",
            claude_event("USAGE LIMIT REACHED"),
            [true, false, false],
        ),
        (
            "claude's 429 rejection",
            claude_event("API Error: Request rejected (429) · this is a temporary limit"),
            [true, false, false],
        ),
        (
            "claude's throttle",
            claude_event("The server is temporarily limiting requests"),
            [true, false, false],
        ),
        (
            "codex's usage limit",
            codex_error("You've hit your usage limit. Upgrade to Pro."),
            [false, true, false],
        ),
        (
            "codex's usage limit, curly apostrophe, in a failed turn",
            codex_failed("You\u{2019}ve hit your usage limit. Try again later."),
            [false, true, false],
        ),
        (
            "a provider 429 for opencode",
            opencode_error("429 Too Many Requests"),
            [false, false, true],
        ),
        (
            "a provider rate limit for opencode",
            opencode_error("Rate_limit exceeded for this model"),
            [false, false, true],
        ),
        (
            "opencode's own wording",
            opencode_error("You’ve hit your quota"),
            [false, false, true],
        ),
        (
            "claude's message in codex's event",
            codex_error("5-hour limit reached"),
            [false, false, false],
        ),
        (
            "an error event with another message",
            claude_event("Something else failed"),
            [false, false, false],
        ),
        (
            "a successful result that says it",
            serde_json::json!({"type": "result", "is_error": false, "result": "You've hit your session limit"}).to_string(),
            [false, false, false],
        ),
        (
            "a test report that says 429",
            "all 429 tests passed".to_owned(),
            [false, false, false],
        ),
        (
            "a test report inside a result that is no error",
            serde_json::json!({"type": "result", "is_error": false, "result": "all 429 tests passed"}).to_string(),
            [false, false, false],
        ),
        (
            "a limit message that is a plain line",
            "You've hit your session limit".to_owned(),
            [false, false, false],
        ),
        (
            "a limit message a tool printed in another kind of event",
            serde_json::json!({"type": "item.completed", "item": {"text": "You've hit your usage limit"}}).to_string(),
            [false, false, false],
        ),
    ];
    for (label, line, want) in &match_rows {
        for ((name, limit), want) in ["claude", "codex", "opencode"]
            .iter()
            .zip(&limits)
            .zip(want)
        {
            if limit.matches(line) != *want {
                wrong.push(format!("{name}'s rule on {label}: want {want}"));
            }
        }
    }
    // The patterns alone: none takes "all 429 tests passed" but opencode's
    // `\b429\b`, which only an error event can show it, and the messages of
    // the other harnesses are matched in the case their writers used or not.
    for (name, spec) in ["claude", "codex"].iter().zip(&built_ins) {
        let set = regex::RegexSetBuilder::new(&spec.rate_limit_patterns)
            .case_insensitive(true)
            .build()
            .unwrap();
        if set.is_match("all 429 tests passed") {
            wrong.push(format!("{name}'s patterns take a test report"));
        }
    }
    // A custom harness's rule has no event: every line is matched raw.
    let mut custom = claude();
    custom.error_event = None;
    custom.rate_limit_patterns = own(&["slow down"]);
    let raw = RateLimit::new(&custom).expect("compiles");
    if !raw.matches("please SLOW DOWN") || raw.matches("all fine") {
        wrong.push("a custom harness's rule on raw lines".to_owned());
    }
    // A pattern that does not compile is refused, not dropped.
    custom.rate_limit_patterns = own(&["(unclosed"]);
    if RateLimit::new(&custom).is_ok() {
        wrong.push("an invalid pattern was accepted".to_owned());
    }
    assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
}

/// The login-refused rule reads what the rate-limit rule does, over its own
/// patterns: a built-in's error event, never its ordinary output.
#[test]
fn the_built_ins_tell_a_refused_login() {
    let refused = |harness: &HarnessSpec, line: &str| {
        RateLimit::login_refused(harness)
            .unwrap()
            .limited(&[line.to_owned()], &[])
    };
    let opencode_event = r#"{"type":"error","timestamp":1,"error":{"type":"provider.auth","message":"Request failed: 401"}}"#;
    let claude_event =
        r#"{"type":"result","is_error":true,"result":"Invalid API key · Please run /login"}"#;
    let codex_event = r#"{"type":"error","message":"unexpected status 401 Unauthorized"}"#;
    let rows = [
        ("opencode's 401", opencode(), opencode_event, true),
        ("claude's invalid key", claude(), claude_event, true),
        ("codex's 401", codex(), codex_event, true),
        (
            "opencode's provider.auth type, whatever its message says",
            opencode(),
            r#"{"type":"error","error":{"type":"provider.auth","message":"Credentials expired"}}"#,
            true,
        ),
        (
            "another opencode error type with such a message is not one",
            opencode(),
            r#"{"type":"error","error":{"type":"provider.overloaded","message":"Credentials expired"}}"#,
            false,
        ),
        (
            "a rate limit is not a refused login",
            opencode(),
            r#"{"type":"error","error":{"message":"Request failed: 429"}}"#,
            false,
        ),
        (
            "ordinary output that says 401 is not an event",
            opencode(),
            "401 tests passed",
            false,
        ),
        (
            "another harness's event shape is not this one's",
            claude(),
            opencode_event,
            false,
        ),
    ];
    for (name, harness, line, want) in rows {
        assert_eq!(refused(&harness, line), want, "{name}");
    }
    let mut custom = claude();
    custom.error_event = None;
    custom.login_refused_patterns = own(&["not logged in"]);
    assert!(refused(&custom, "Error: Not logged in"), "a custom line");
}
