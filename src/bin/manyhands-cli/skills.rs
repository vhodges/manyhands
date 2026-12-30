//! `skills list`, `skills install` and `skills check`: the published skills
//! (`skills/` of a checkout or a release) and their installation into the
//! directory an agent harness reads them from.
//!
//! All three are catalogued as reads that refuse `--repo` and open no
//! registry data. `install` shows what it would change and writes only with
//! `--confirm`; `check` answers `ok` whatever it finds, and a script reads
//! `current`, as it reads `ready` of `factory check`.

use std::path::{Path, PathBuf};

use clap::ArgMatches;
use manyhands::{
    repository::ReadError,
    results::{Envelope, ResultCode, Scope},
    skills::{self, Entry, Harness, State},
};
use serde::Serialize;

use crate::{
    dispatch::read_output,
    mutate::Session,
    render::{Human, Output},
};

#[derive(Debug, Serialize)]
pub struct SkillDto {
    pub name: String,
    /// Every file of the skill, relative to its directory.
    pub files: Vec<String>,
    /// `missing`, `current` or `differs` in the destination; null for `list`.
    pub state: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct SkillsDto {
    pub source: String,
    /// Null for `list`.
    pub destination: Option<String>,
    pub skills: Vec<SkillDto>,
    /// Every skill is current in the destination (after the copy, for an
    /// applied install); null for `list`.
    pub current: Option<bool>,
    /// `install --confirm` wrote the destination.
    pub applied: bool,
}

fn invalid() -> ReadError {
    ReadError::new(ResultCode::InvalidInput)
}

fn source(args: &ArgMatches, cwd: &Path) -> Result<PathBuf, ReadError> {
    match args.get_one::<String>("source") {
        Some(given) => {
            let path = cwd.join(given);
            if path.is_dir() {
                Ok(path)
            } else {
                Err(ReadError::new(ResultCode::PathNotFound))
            }
        }
        None => skills::default_source(std::env::current_exe().ok().as_deref(), cwd)
            .ok_or_else(|| ReadError::new(ResultCode::PathNotFound)),
    }
}

/// `--dest <dir>`, or `--target <harness>` with `--scope`: exactly one way.
fn destination(args: &ArgMatches, cwd: &Path) -> Result<PathBuf, ReadError> {
    let dest = args.get_one::<String>("dest");
    let target = args.get_one::<String>("target");
    let scope = args.get_one::<String>("scope");
    match (dest, target) {
        (Some(dest), None) if scope.is_none() => Ok(cwd.join(dest)),
        (None, Some(target)) => {
            let harness = match target.as_str() {
                "claude" => Harness::Claude,
                "agents" => Harness::Agents,
                _ => return Err(invalid()),
            };
            let scope = match scope.map(String::as_str) {
                None | Some("project") => skills::Scope::Project,
                Some("user") => skills::Scope::User,
                Some(_) => return Err(invalid()),
            };
            let home = std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(PathBuf::from)
                .filter(|home| home.is_absolute());
            match (scope, home) {
                (skills::Scope::User, None) => Err(invalid()),
                (scope, home) => Ok(skills::harness_directory(
                    harness,
                    scope,
                    cwd,
                    home.as_deref().unwrap_or(cwd),
                )),
            }
        }
        _ => Err(invalid()),
    }
}

fn dto(source: &Path, destination: Option<&Path>, entries: Vec<Entry>, applied: bool) -> SkillsDto {
    let current =
        destination.map(|_| applied || entries.iter().all(|entry| entry.state == State::Current));
    SkillsDto {
        source: source.to_string_lossy().into_owned(),
        destination: destination.map(|path| path.to_string_lossy().into_owned()),
        skills: entries
            .into_iter()
            .map(|entry| SkillDto {
                name: entry.skill.name,
                files: entry.skill.files,
                state: destination.map(|_| entry.state.as_str()),
            })
            .collect(),
        current,
        applied,
    }
}

fn io_error(_: std::io::Error) -> ReadError {
    ReadError::new(ResultCode::InternalError)
}

fn render(data: &SkillsDto) -> Human {
    let mut out = format!("source  {}\n", data.source);
    if let Some(destination) = &data.destination {
        out.push_str(&format!("destination  {destination}\n"));
    }
    for skill in &data.skills {
        out.push_str(&format!("{}  {}\n", skill.state.unwrap_or("-"), skill.name));
        if skill.state.is_none() {
            for file in &skill.files {
                out.push_str(&format!("  {file}\n"));
            }
        }
    }
    let mut human = Human {
        stdout: out,
        notes: Vec::new(),
    };
    if data.destination.is_some() && !data.applied && data.current == Some(false) {
        human.notes.push(
            "Nothing was written. Add --confirm to install what is missing or differs.".to_owned(),
        );
    }
    human
}

fn answer(
    verb: &'static str,
    command: &str,
    args: &ArgMatches,
) -> Result<Envelope<SkillsDto>, ReadError> {
    let cwd = std::env::current_dir().map_err(io_error)?;
    let source = source(args, &cwd)?;
    let (data, code) = match verb {
        "list" => {
            let entries = skills::list(&source)
                .map_err(io_error)?
                .into_iter()
                .map(|skill| Entry {
                    skill,
                    state: State::Current,
                })
                .collect();
            (dto(&source, None, entries, false), ResultCode::Ok)
        }
        "check" => {
            let destination = destination(args, &cwd)?;
            let entries = skills::compare(&source, &destination).map_err(io_error)?;
            (
                dto(&source, Some(&destination), entries, false),
                ResultCode::Ok,
            )
        }
        _ => {
            let destination = destination(args, &cwd)?;
            let entries = skills::compare(&source, &destination).map_err(io_error)?;
            let nothing = entries.iter().all(|entry| entry.state == State::Current);
            let confirmed = args.get_flag("confirm");
            if confirmed && !nothing {
                skills::install(&source, &destination).map_err(io_error)?;
            }
            let code = if confirmed && nothing {
                ResultCode::AlreadyApplied
            } else {
                ResultCode::Ok
            };
            let applied = confirmed && !nothing;
            (dto(&source, Some(&destination), entries, applied), code)
        }
    };
    Ok(Envelope::read_answer(command, Scope::default(), code, data))
}

/// `skills list`, `skills install` or `skills check`, by `verb`.
pub fn run(session: &Session, verb: &'static str, args: &ArgMatches) -> Output {
    let command = match verb {
        "list" => "skills list",
        "check" => "skills check",
        _ => "skills install",
    };
    read_output(command, session.json, answer(verb, command, args), render)
}
