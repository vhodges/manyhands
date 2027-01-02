//! The built-in harness profiles (K-2) and the rate-limit rule (K-6).
//!
//! A built-in is a [`HarnessSpec`] like any a `[harness.<name>]` table makes;
//! `factory.toml` adjusts it, and everything that reads the harnesses sees
//! all three. The rate-limit rule reads a built-in's own error event, never
//! its ordinary output, so that a test report that says "429 tests passed",
//! or a tool echoing a limit message, is not a limit.

use std::path::PathBuf;

use regex::{Regex, RegexBuilder, RegexSet, RegexSetBuilder};
use serde_json::Value;

use super::{ErrorEvent, HarnessSpec, Login};

fn own(list: &[&str]) -> Vec<String> {
    list.iter().map(|text| (*text).to_owned()).collect()
}

fn paths(list: &[&str]) -> Vec<PathBuf> {
    list.iter().map(PathBuf::from).collect()
}

/// The three built-in profiles, in K-2's order: `claude`, `codex`,
/// `opencode`.
pub(super) fn built_in_harnesses() -> [HarnessSpec; 3] {
    [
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
        },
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
        },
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
        },
    ]
}

/// The built-in whose name is `name`.
pub(super) fn built_in(name: &str) -> Option<HarnessSpec> {
    built_in_harnesses()
        .into_iter()
        .find(|harness| harness.name == name)
}

/// One pattern, compiled without regard to case (decision 14).
pub(super) fn compile_pattern(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern).case_insensitive(true).build()
}

/// All of a harness's patterns as one set, without regard to case.
pub(super) fn compile_patterns(patterns: &[String]) -> Result<RegexSet, regex::Error> {
    RegexSetBuilder::new(patterns)
        .case_insensitive(true)
        .build()
}

impl ErrorEvent {
    /// The message of `line` when it is this harness's error event (K-2): the
    /// line parsed as a JSON object of the harness's shape, and the text it
    /// carries. Another harness's event, a line that is not a JSON object and
    /// an event with no text are `None`.
    #[cfg_attr(
        all(not(target_os = "linux"), not(test)),
        expect(dead_code, reason = "only the Linux host judges a run")
    )]
    pub(super) fn message(self, line: &str) -> Option<String> {
        let Value::Object(object) = serde_json::from_str(line).ok()? else {
            return None;
        };
        let kind = object.get("type")?.as_str()?;
        let text = match (self, kind) {
            (ErrorEvent::Claude, "result")
                if object.get("is_error") == Some(&Value::Bool(true)) =>
            {
                object.get("result")
            }
            (ErrorEvent::Codex, "error") => object.get("message"),
            (ErrorEvent::Codex, "turn.failed") => object.get("error")?.get("message"),
            (ErrorEvent::OpenCode, "error") => object.get("error")?.get("message"),
            _ => None,
        }?;
        text.as_str().map(str::to_owned)
    }

    /// The type OpenCode's error event gives its error (`provider.auth` for
    /// a refused login), whatever its message says; `None` for any other
    /// line, event or harness.
    #[cfg_attr(
        all(not(target_os = "linux"), not(test)),
        expect(dead_code, reason = "only the Linux host judges a run")
    )]
    pub(super) fn error_type(self, line: &str) -> Option<String> {
        let Value::Object(object) = serde_json::from_str(line).ok()? else {
            return None;
        };
        match (self, object.get("type")?.as_str()?) {
            (ErrorEvent::OpenCode, "error") => {
                Some(object.get("error")?.get("type")?.as_str()?.to_owned())
            }
            _ => None,
        }
    }
}

/// A harness's rate-limit rule (K-6): its patterns, matched without regard
/// to case, and where.
#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "only the Linux host judges a run")
)]
pub(super) struct RateLimit {
    patterns: RegexSet,
    event: Option<ErrorEvent>,
    /// Whether the error event's own type counts too, beside its message
    /// (a refused login's rule only).
    by_type: bool,
}

#[cfg_attr(
    all(not(target_os = "linux"), not(test)),
    expect(dead_code, reason = "only the Linux host judges a run")
)]
impl RateLimit {
    /// The rule of `harness`; an error when a pattern does not compile (the
    /// reader refuses such a file, so a harness it read always compiles).
    pub(super) fn new(harness: &HarnessSpec) -> Result<RateLimit, regex::Error> {
        Ok(RateLimit {
            patterns: compile_patterns(&harness.rate_limit_patterns)?,
            event: harness.error_event,
            by_type: false,
        })
    }

    /// The rule that tells a refused login (`login_refused_patterns`): the
    /// same matching as a rate limit's, over other patterns. What it reads is
    /// a worker's output, which the worker can forge: a forged refusal pauses
    /// the agents of the worker's own harness and tells the operator, which
    /// is all it can do.
    pub(super) fn login_refused(harness: &HarnessSpec) -> Result<RateLimit, regex::Error> {
        Ok(RateLimit {
            patterns: compile_patterns(&harness.login_refused_patterns)?,
            event: harness.error_event,
            by_type: true,
        })
    }

    /// Whether a harness that ended with a failure on its own was rate
    /// limited, by the lines its streams ended with: for a harness with an
    /// error event, a standard-output line that is that event and whose
    /// message a pattern matches; for one without, a line of either stream a
    /// pattern matches.
    #[cfg_attr(
        all(not(target_os = "linux"), not(test)),
        expect(dead_code, reason = "only the Linux host judges a run")
    )]
    pub(super) fn limited(&self, stdout: &[String], stderr: &[String]) -> bool {
        stdout.iter().any(|line| self.matches(line))
            || (self.event.is_none() && stderr.iter().any(|line| self.matches(line)))
    }

    /// Whether `line` of the harness's output is a rate limit: for a harness
    /// with an error event, a line that is that event and whose message a
    /// pattern matches; for one without, a line a pattern matches.
    pub(super) fn matches(&self, line: &str) -> bool {
        match self.event {
            Some(event) => {
                event
                    .message(line)
                    .is_some_and(|message| self.patterns.is_match(&message))
                    || (self.by_type
                        && event
                            .error_type(line)
                            .is_some_and(|kind| self.patterns.is_match(&kind)))
            }
            None => self.patterns.is_match(line),
        }
    }
}
