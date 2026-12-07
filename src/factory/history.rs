//! What the guard and the approval check share in reading a clone's
//! history: the repository checks, the bounded reader every object goes
//! through, and reachability.
//!
//! The history is the worker's or a stranger's input: nothing here trusts a
//! file under the Git directory, a ref or an object until it has been
//! checked, and every walk is iterative.

use std::{collections::BTreeSet, fmt::Display, fs, io, path::Path};

use git2::{Commit, ErrorCode, ObjectType, Oid, Repository};

/// Why the clone or its history cannot be judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryProblem {
    /// An `info/grafts` file: libgit2 applies it whenever it parses a commit.
    Grafts,
    /// A non-empty `shallow` file.
    Shallow,
    /// A ref under `refs/replace/`.
    ReplaceRefs,
    /// An `objects/info/alternates` file: objects from outside the clone.
    Alternates,
    /// A commit-graph file or folder, which libgit2 trusts over the commits.
    CommitGraph,
    /// An object the history names and the clone lacks.
    MissingObject(Oid),
    /// An object of another type than its use requires.
    WrongObjectType(Oid),
    /// An object over its size bound, or more than a bound allows; with the
    /// object when one is to blame.
    TooLarge(Option<Oid>),
    /// Something that cannot be read, with the reason.
    Unreadable(String),
}

/// What a check may read, counted per check. [`Bounds::DEFAULT`] holds the
/// values of the Cycle document's K-3; tests build smaller ones to show each
/// bound's logic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Bounds {
    /// The size of a commit object, read from its header.
    pub(crate) commit_bytes: usize,
    /// New commits, counted while they are enumerated.
    pub(crate) new_commits: usize,
    /// New tickets.
    pub(crate) new_tickets: usize,
}

impl Bounds {
    pub(crate) const DEFAULT: Bounds = Bounds {
        commit_bytes: 1024 * 1024,
        new_commits: 10_000,
        new_tickets: 100,
    };
}

pub(crate) fn unreadable(error: impl Display) -> HistoryProblem {
    HistoryProblem::Unreadable(error.to_string())
}

/// Refuses a clone that holds a file or a ref that changes what its history
/// reads as, before any history is read. Each file is looked for in the Git
/// directory and in the common directory, directly: `Repository::is_shallow`
/// answers false on an error.
pub(crate) fn check_repository(repository: &Repository) -> Result<(), HistoryProblem> {
    let mut directories = vec![repository.path()];
    if repository.commondir() != repository.path() {
        directories.push(repository.commondir());
    }
    for directory in &directories {
        if exists(&directory.join("info").join("grafts"))? {
            return Err(HistoryProblem::Grafts);
        }
    }
    for directory in &directories {
        match fs::metadata(directory.join("shallow")) {
            Ok(metadata) if metadata.len() > 0 => return Err(HistoryProblem::Shallow),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(unreadable(error)),
        }
    }
    let references = repository.references().map_err(unreadable)?;
    for reference in references {
        let reference = reference.map_err(unreadable)?;
        if reference.name_bytes().starts_with(b"refs/replace/") {
            return Err(HistoryProblem::ReplaceRefs);
        }
    }
    for directory in &directories {
        if exists(&directory.join("objects").join("info").join("alternates"))? {
            return Err(HistoryProblem::Alternates);
        }
    }
    for directory in &directories {
        let info = directory.join("objects").join("info");
        if exists(&info.join("commit-graph"))? || exists(&info.join("commit-graphs"))? {
            return Err(HistoryProblem::CommitGraph);
        }
    }
    Ok(())
}

/// Whether anything is at `path`, a dangling link included.
fn exists(path: &Path) -> Result<bool, HistoryProblem> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(unreadable(error)),
    }
}

/// Reads the objects of one check, each through its header first, for its
/// type and its size, and then its content.
pub(crate) struct Reader<'a> {
    repository: &'a Repository,
    bounds: Bounds,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(repository: &'a Repository, bounds: Bounds) -> Reader<'a> {
        Reader { repository, bounds }
    }

    pub(crate) fn repository(&self) -> &'a Repository {
        self.repository
    }

    /// The type and the size of `oid`, without reading its content.
    pub(crate) fn header(&self, oid: Oid) -> Result<(usize, ObjectType), HistoryProblem> {
        let odb = self.repository.odb().map_err(unreadable)?;
        odb.read_header(oid).map_err(|error| match error.code() {
            ErrorCode::NotFound => HistoryProblem::MissingObject(oid),
            _ => unreadable(error),
        })
    }

    /// The commit `oid`: its type is a commit and its size within the bound
    /// before it is read.
    pub(crate) fn commit(&self, oid: Oid) -> Result<Commit<'a>, HistoryProblem> {
        let (size, kind) = self.header(oid)?;
        if kind != ObjectType::Commit {
            return Err(HistoryProblem::WrongObjectType(oid));
        }
        if size > self.bounds.commit_bytes {
            return Err(HistoryProblem::TooLarge(Some(oid)));
        }
        self.repository
            .find_commit(oid)
            .map_err(|error| match error.code() {
                ErrorCode::NotFound => HistoryProblem::MissingObject(oid),
                _ => unreadable(error),
            })
    }
}

/// Whether `ancestor` is `commit` or one of its ancestors. Both commits have
/// been read already: libgit2 answers from the parents it parses.
pub(crate) fn is_ancestor(
    reader: &Reader<'_>,
    ancestor: Oid,
    commit: Oid,
) -> Result<bool, HistoryProblem> {
    if ancestor == commit {
        return Ok(true);
    }
    reader
        .repository
        .graph_descendant_of(commit, ancestor)
        .map_err(unreadable)
}

/// The commits reachable from `tips` that are not in `stop`, and the `stop`
/// commits the walk reached, each once. Every commit is read, so a missing
/// one names itself. With a `limit`, the commits read and the commits queued
/// to be read together stay within it: past it the walk gives up with
/// `TooLarge` before it reads another, so a commit that lists thousands of
/// parents costs no more than the limit.
pub(crate) fn reachable(
    reader: &Reader<'_>,
    tips: &[Oid],
    stop: &BTreeSet<Oid>,
    limit: Option<usize>,
) -> Result<(Vec<Oid>, Vec<Oid>), HistoryProblem> {
    let mut walk = Walk {
        stop,
        limit,
        seen: BTreeSet::new(),
        commits: Vec::new(),
        stops: Vec::new(),
        pending: Vec::new(),
    };
    // The first tip and the first parent are walked first.
    for tip in tips.iter().rev() {
        walk.queue(*tip)?;
    }
    while let Some(oid) = walk.pending.pop() {
        let commit = reader.commit(oid)?;
        walk.commits.push(oid);
        for parent in commit.parent_ids().collect::<Vec<_>>().into_iter().rev() {
            walk.queue(parent)?;
        }
    }
    Ok((walk.commits, walk.stops))
}

/// The state of a [`reachable`] walk. A commit is marked seen when it is
/// queued, so the queue holds each commit once.
struct Walk<'a> {
    stop: &'a BTreeSet<Oid>,
    limit: Option<usize>,
    seen: BTreeSet<Oid>,
    commits: Vec<Oid>,
    stops: Vec<Oid>,
    /// Commits to read, none of them in `stop`.
    pending: Vec<Oid>,
}

impl Walk<'_> {
    /// Queues `oid` for reading, unless it was queued before; a stop commit
    /// is recorded and not queued.
    fn queue(&mut self, oid: Oid) -> Result<(), HistoryProblem> {
        if !self.seen.insert(oid) {
            return Ok(());
        }
        if self.stop.contains(&oid) {
            self.stops.push(oid);
            return Ok(());
        }
        if self
            .limit
            .is_some_and(|limit| self.commits.len() + self.pending.len() >= limit)
        {
            return Err(HistoryProblem::TooLarge(None));
        }
        self.pending.push(oid);
        Ok(())
    }
}
