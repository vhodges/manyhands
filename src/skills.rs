//! The published skills (`skills/` in a checkout or a release) and their
//! installation into the directory an agent harness reads them from.
//!
//! A skill is a directory with a `SKILL.md`. The set is installed whole and by
//! copy: the skills link to each other by relative path, so they must sit side
//! by side. Installing replaces each differing skill directory as a whole and
//! never touches a directory whose name the source does not hold.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process,
};

/// What an installed skill is, against the source's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// The destination has no such directory.
    Missing,
    /// Same files, same bytes.
    Current,
    /// The directory is there and differs in a file, an extra file or a
    /// missing one.
    Differs,
}

impl State {
    pub const ALL: [State; 3] = [State::Missing, State::Current, State::Differs];

    pub const fn as_str(self) -> &'static str {
        match self {
            State::Missing => "missing",
            State::Current => "current",
            State::Differs => "differs",
        }
    }
}

/// One skill of the source: its name and every file in it, as `/`-separated
/// paths relative to the skill directory, sorted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub files: Vec<String>,
}

/// A skill and, once compared with a destination, its state there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub skill: Skill,
    pub state: State,
}

/// The harnesses whose skills directory is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Harness {
    /// Claude Code: `.claude/skills`.
    Claude,
    /// The agent-skill directory Codex and other readers share:
    /// `.agents/skills`.
    Agents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Under the project directory.
    Project,
    /// Under the person's home directory.
    User,
}

impl Harness {
    fn directory(self) -> &'static str {
        match self {
            Harness::Claude => ".claude/skills",
            Harness::Agents => ".agents/skills",
        }
    }
}

/// The directory `harness` reads skills from, for the project at `project` or
/// for the person whose home directory is `home`.
pub fn harness_directory(harness: Harness, scope: Scope, project: &Path, home: &Path) -> PathBuf {
    match scope {
        Scope::Project => project,
        Scope::User => home,
    }
    .join(harness.directory())
}

/// The source directory when none is given: `skills/` next to the executable
/// (a release archive), `../Resources/skills` of it (the macOS app), or
/// `skills/` of `start` or of the nearest directory above it (a checkout).
pub fn default_source(executable: Option<&Path>, start: &Path) -> Option<PathBuf> {
    let is_source = |path: &Path| path.join("manyhands-overview").join("SKILL.md").is_file();
    let beside = executable
        .and_then(Path::parent)
        .into_iter()
        .flat_map(|directory| {
            [
                directory.join("skills"),
                directory.join("../Resources/skills"),
            ]
        });
    beside
        .chain(start.ancestors().map(|directory| directory.join("skills")))
        .find(|path| is_source(path))
}

/// Every file under `directory`, as sorted `/`-separated relative paths.
/// Anything but a regular file or a directory is refused: a skill is copied,
/// never linked.
fn files_under(directory: &Path) -> io::Result<Vec<String>> {
    fn walk(directory: &Path, prefix: &str, found: &mut Vec<String>) -> io::Result<()> {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name().into_string().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "a file name is not UTF-8")
            })?;
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(&entry.path(), &relative, found)?;
            } else if kind.is_file() {
                found.push(relative);
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "a skill holds something that is not a file or a directory",
                ));
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    walk(directory, "", &mut found)?;
    found.sort();
    Ok(found)
}

/// The skills of `source`: each directory directly under it that holds a
/// `SKILL.md`, by name. Other entries (`README.md`) are not skills.
pub fn list(source: &Path) -> io::Result<Vec<Skill>> {
    let mut skills = Vec::new();
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || !entry.path().join("SKILL.md").is_file() {
            continue;
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a skill name is not UTF-8"))?;
        let files = files_under(&entry.path())?;
        skills.push(Skill { name, files });
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(skills)
}

fn state_of(source: &Path, destination: &Path, skill: &Skill) -> io::Result<State> {
    let installed = destination.join(&skill.name);
    match fs::symlink_metadata(&installed) {
        Ok(metadata) if metadata.file_type().is_dir() => {}
        // A file or a link in the skill's place differs: it is replaced
        // without following it.
        Ok(_) => return Ok(State::Differs),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(State::Missing),
        Err(error) => return Err(error),
    }
    // An installed skill that holds a link or another unsupported entry
    // differs: it is replaced whole, without following the entry.
    let held = match files_under(&installed) {
        Ok(held) => held,
        Err(error) if error.kind() == io::ErrorKind::InvalidData => return Ok(State::Differs),
        Err(error) => return Err(error),
    };
    if held != skill.files {
        return Ok(State::Differs);
    }
    for file in &skill.files {
        if fs::read(source.join(&skill.name).join(file))? != fs::read(installed.join(file))? {
            return Ok(State::Differs);
        }
    }
    Ok(State::Current)
}

/// Every skill of `source` with its state in `destination`.
pub fn compare(source: &Path, destination: &Path) -> io::Result<Vec<Entry>> {
    list(source)?
        .into_iter()
        .map(|skill| {
            let state = state_of(source, destination, &skill)?;
            Ok(Entry { skill, state })
        })
        .collect()
}

/// A new, empty staging directory beside the installed skills. It is created
/// exclusively under a name of its own, so it never reuses or removes an
/// entry this invocation did not make.
fn create_staging(destination: &Path, name: &str) -> io::Result<PathBuf> {
    for attempt in 0u32.. {
        let staging = destination.join(format!(".{name}.installing-{}-{attempt}", process::id()));
        match fs::create_dir(&staging) {
            Ok(()) => return Ok(staging),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    unreachable!("the attempts are unbounded")
}

/// Copies every skill that is missing or differs into `destination`, each
/// replaced whole: a file the source no longer has goes with the old copy.
/// Gives the comparison made before the copy.
pub fn install(source: &Path, destination: &Path) -> io::Result<Vec<Entry>> {
    let entries = compare(source, destination)?;
    fs::create_dir_all(destination)?;
    for entry in entries.iter().filter(|entry| entry.state != State::Current) {
        let name = &entry.skill.name;
        let staging = create_staging(destination, name)?;
        let copied = (|| -> io::Result<()> {
            for file in &entry.skill.files {
                let target = staging.join(file);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(source.join(name).join(file), &target)?;
            }
            Ok(())
        })();
        if let Err(error) = copied {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
        let installed = destination.join(name);
        if fs::symlink_metadata(&installed).is_ok() {
            if installed.is_dir() && !fs::symlink_metadata(&installed)?.file_type().is_symlink() {
                fs::remove_dir_all(&installed)?;
            } else {
                fs::remove_file(&installed)?;
            }
        }
        fs::rename(&staging, &installed)?;
    }
    Ok(entries)
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
