//! What the guard and the approval check share in reading a clone's
//! history: the repository checks, the bounded reader every object goes
//! through, and reachability.
//!
//! The history is the worker's or a stranger's input: nothing here trusts a
//! file under the Git directory, a ref or an object until it has been
//! checked, and every walk is iterative.

use std::{
    cell::RefCell,
    cmp::Ordering,
    collections::{BTreeSet, HashMap, HashSet},
    fmt::Display,
    fs, io,
    path::Path,
};

use git2::{Commit, ErrorClass, ErrorCode, ObjectType, Oid, Repository, Tree, TreeEntry};

use super::paths::special_fold;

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
    /// A tree that is not well formed (K-2): a name, a mode, an order or a
    /// repeat that Git does not write.
    MalformedTree(Oid),
    /// A tree holding an entry that Git's file systems read as `.git`.
    GitDirectory(Oid),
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
    /// The size of one tree object, read from its header.
    pub(crate) tree_bytes: usize,
    /// Distinct trees validated.
    pub(crate) distinct_trees: usize,
    /// Tree entries validated, in all.
    pub(crate) entries_in_all: usize,
    /// Tree bytes read, in all.
    pub(crate) bytes_in_all: usize,
    /// Levels of trees in a walk.
    pub(crate) depth: usize,
    /// The length of a path in a walk.
    pub(crate) path_bytes: usize,
}

impl Bounds {
    pub(crate) const DEFAULT: Bounds = Bounds {
        commit_bytes: 1024 * 1024,
        new_commits: 10_000,
        new_tickets: 100,
        tree_bytes: 16 * 1024 * 1024,
        distinct_trees: 1_000_000,
        entries_in_all: 20_000_000,
        bytes_in_all: 1024 * 1024 * 1024,
        depth: 128,
        path_bytes: 4096,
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
    counters: RefCell<Counters>,
}

/// What a check has read so far. A borrow of it is never held across another
/// call on the reader.
#[derive(Default)]
struct Counters {
    /// The distinct trees: validated or queued by a walk.
    counted: HashSet<Oid>,
    /// The trees whose validation is done.
    validated: HashSet<Oid>,
    /// Tree entries validated, in all.
    entries: usize,
    /// Tree bytes read, in all.
    bytes: usize,
    /// The extent of each tree a walk has finished.
    extents: HashMap<Oid, Extent>,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(repository: &'a Repository, bounds: Bounds) -> Reader<'a> {
        Reader {
            repository,
            bounds,
            counters: RefCell::new(Counters::default()),
        }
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

impl<'a> Reader<'a> {
    /// The tree `oid`, validated whole (K-2) once per check. Its header comes
    /// first, for its type and size; each bound is checked before the work it
    /// bounds: the size, the distinct and in-all byte counts before the tree
    /// is read, and the entry count after it is parsed and before any entry is
    /// looked at. A tree already validated is returned without counting again.
    pub(crate) fn tree(&self, oid: Oid) -> Result<Tree<'a>, HistoryProblem> {
        if self.counters.borrow().validated.contains(&oid) {
            return self.read_tree(oid);
        }
        let (size, kind) = self.header(oid)?;
        if kind != ObjectType::Tree {
            return Err(HistoryProblem::WrongObjectType(oid));
        }
        if size > self.bounds.tree_bytes {
            return Err(HistoryProblem::TooLarge(Some(oid)));
        }
        {
            let mut counters = self.counters.borrow_mut();
            if !counters.counted.contains(&oid) {
                if counters.counted.len() >= self.bounds.distinct_trees {
                    return Err(HistoryProblem::TooLarge(Some(oid)));
                }
                counters.counted.insert(oid);
            }
            match counters.bytes.checked_add(size) {
                Some(total) if total <= self.bounds.bytes_in_all => counters.bytes = total,
                _ => return Err(HistoryProblem::TooLarge(Some(oid))),
            }
        }
        let tree = self.read_tree(oid)?;
        {
            let mut counters = self.counters.borrow_mut();
            match counters.entries.checked_add(tree.len()) {
                Some(total) if total <= self.bounds.entries_in_all => counters.entries = total,
                _ => return Err(HistoryProblem::TooLarge(Some(oid))),
            }
        }
        check_entries(oid, &tree, size)?;
        for entry in tree.iter() {
            self.check_entry_type(&entry)?;
        }
        self.counters.borrow_mut().validated.insert(oid);
        Ok(tree)
    }

    /// `find_tree`, its failures named: a parse failure is a malformed tree.
    fn read_tree(&self, oid: Oid) -> Result<Tree<'a>, HistoryProblem> {
        self.repository
            .find_tree(oid)
            .map_err(|error| match (error.code(), error.class()) {
                (ErrorCode::NotFound, _) => HistoryProblem::MissingObject(oid),
                // libgit2 reports a tree it cannot parse in the tree class.
                (_, ErrorClass::Tree) => HistoryProblem::MalformedTree(oid),
                _ => unreadable(error),
            })
    }

    /// The type of what an entry names, from its header: a tree for a
    /// folder, a blob for a file or a link, and nothing for a submodule,
    /// which names a commit outside the clone.
    fn check_entry_type(&self, entry: &TreeEntry<'_>) -> Result<(), HistoryProblem> {
        let expected = match entry.filemode_raw() {
            FOLDER => ObjectType::Tree,
            SUBMODULE => return Ok(()),
            _ => ObjectType::Blob,
        };
        let (_, kind) = self.header(entry.id())?;
        if kind == expected {
            Ok(())
        } else {
            Err(HistoryProblem::WrongObjectType(entry.id()))
        }
    }

    /// Validates every tree reachable from `root` through [`Reader::tree`],
    /// each distinct tree once, and bounds the depth and the path length of
    /// every route to every entry without walking the routes (K-3).
    ///
    /// The walk is a stack of frames, one per tree on the current route, so it
    /// is never deeper than the depth bound. A tree's extent (its height in
    /// levels and its longest path below it) is stored when its frame is
    /// popped. A folder entry is judged when it is taken from its frame's
    /// list: a child with a stored extent is checked against this route's
    /// level and prefix and merged into this tree's extent; any other child is
    /// walked. So a subtree met again on a deeper or longer route is judged on
    /// that route, and no check waits for a read it could have refused.
    pub(crate) fn check_trees(&self, root: Oid) -> Result<(), HistoryProblem> {
        if self.counters.borrow().extents.contains_key(&root) {
            return Ok(());
        }
        let mut stack = vec![self.enter(root, 1, 0)?];
        while let Some(top) = stack.len().checked_sub(1) {
            if stack[top].next < stack[top].children.len() {
                let (child, name) = stack[top].children[stack[top].next];
                stack[top].next += 1;
                let known = self.counters.borrow().extents.get(&child).copied();
                match known {
                    Some(extent) => self.merge(&mut stack[top], name, extent)?,
                    None => {
                        stack[top].current = name;
                        let level = stack[top].level + 1;
                        let prefix = stack[top].prefix + name + 1;
                        stack.push(self.enter(child, level, prefix)?);
                    }
                }
            } else if let Some(done) = stack.pop() {
                let extent = Extent {
                    height: done.height,
                    longest: done.longest,
                };
                self.counters.borrow_mut().extents.insert(done.oid, extent);
                if let Some(parent) = stack.last_mut() {
                    let name = parent.current;
                    parent.absorb(name, extent);
                }
            }
        }
        Ok(())
    }

    /// Reads the tree `oid` at `level`, its entries' paths starting with
    /// `prefix` bytes, and lists its folder entries: each distinct child once
    /// with the longest name that points to it, in entry order. Every entry's
    /// path and every folder's level is checked here, before any child is
    /// read, and the children not yet counted are counted as queued.
    fn enter(&self, oid: Oid, level: usize, prefix: usize) -> Result<Frame, HistoryProblem> {
        let tree = self.tree(oid)?;
        let mut children: Vec<(Oid, usize)> = Vec::new();
        let mut index: HashMap<Oid, usize> = HashMap::new();
        let mut longest = 0;
        for entry in tree.iter() {
            let name = entry.name_bytes().len();
            if prefix.saturating_add(name) > self.bounds.path_bytes {
                return Err(HistoryProblem::TooLarge(Some(oid)));
            }
            longest = longest.max(name);
            if entry.filemode_raw() != FOLDER {
                continue;
            }
            if level + 1 > self.bounds.depth {
                return Err(HistoryProblem::TooLarge(Some(oid)));
            }
            match index.get(&entry.id()) {
                Some(&at) => children[at].1 = children[at].1.max(name),
                None => {
                    index.insert(entry.id(), children.len());
                    children.push((entry.id(), name));
                }
            }
        }
        {
            let mut counters = self.counters.borrow_mut();
            let fresh: Vec<Oid> = children
                .iter()
                .map(|(child, _)| *child)
                .filter(|child| !counters.counted.contains(child))
                .collect();
            if counters.counted.len() + fresh.len() > self.bounds.distinct_trees {
                return Err(HistoryProblem::TooLarge(Some(oid)));
            }
            counters.counted.extend(fresh);
        }
        Ok(Frame {
            oid,
            level,
            prefix,
            children,
            next: 0,
            current: 0,
            height: 1,
            longest,
        })
    }

    /// Takes a child whose extent is stored: checks it at `frame`'s level and
    /// prefix, and merges it into `frame`'s extent.
    fn merge(&self, frame: &mut Frame, name: usize, extent: Extent) -> Result<(), HistoryProblem> {
        if frame.level + extent.height > self.bounds.depth
            || (extent.longest > 0
                && frame
                    .prefix
                    .saturating_add(name)
                    .saturating_add(1)
                    .saturating_add(extent.longest)
                    > self.bounds.path_bytes)
        {
            return Err(HistoryProblem::TooLarge(Some(frame.oid)));
        }
        frame.absorb(name, extent);
        Ok(())
    }
}

/// How far a tree reaches below itself: the levels of trees from it down
/// (1 for a tree with no folder in it) and the length of its longest path.
#[derive(Clone, Copy)]
struct Extent {
    height: usize,
    longest: usize,
}

/// A tree on the route of a [`Reader::check_trees`] walk.
struct Frame {
    oid: Oid,
    level: usize,
    /// The bytes of path before this tree's entry names.
    prefix: usize,
    /// The folder children, each with the longest name that points to it.
    children: Vec<(Oid, usize)>,
    next: usize,
    /// The name length of the child being walked.
    current: usize,
    height: usize,
    longest: usize,
}

impl Frame {
    /// Merges a child's extent, reached under a name of `name` bytes.
    fn absorb(&mut self, name: usize, child: Extent) {
        self.height = self.height.max(1 + child.height);
        if child.longest > 0 {
            self.longest = self.longest.max(name + 1 + child.longest);
        }
    }
}

const FOLDER: i32 = 0o040000;
const SUBMODULE: i32 = 0o160000;

/// K-2 for one tree, from its entries alone: names, modes, Git's order, no
/// name twice (a file and a folder included), no `.git`, and the bytes Git
/// writes, so that a mode written `+100644` or `0100644`, which libgit2 reads
/// as `100644`, is refused. `size` is the tree object's size.
fn check_entries(oid: Oid, tree: &Tree<'_>, size: usize) -> Result<(), HistoryProblem> {
    let malformed = HistoryProblem::MalformedTree(oid);
    let mut files: HashSet<Vec<u8>> = HashSet::new();
    let mut previous: Option<(Vec<u8>, bool)> = None;
    let mut canonical = 0usize;
    for entry in tree.iter() {
        let name = entry.name_bytes();
        if name.is_empty()
            || name == b"."
            || name == b".."
            || name.contains(&b'/')
            || name.contains(&b'\\')
        {
            return Err(malformed);
        }
        let mode = entry.filemode_raw();
        if !matches!(mode, FOLDER | 0o100644 | 0o100755 | 0o120000 | SUBMODULE) {
            return Err(malformed);
        }
        let folder = mode == FOLDER;
        // Git's order compares a folder's name as if it ended in `/`.
        if let Some((before, before_folder)) = &previous {
            let before_key = before.iter().chain(before_folder.then_some(&b'/'));
            let key = name.iter().chain(folder.then_some(&b'/'));
            if before_key.cmp(key) != Ordering::Less {
                return Err(malformed);
            }
        }
        // A file's key sorts before its folder twin's, so remembering the
        // files is enough to find the twin.
        if folder {
            if files.contains(name) {
                return Err(malformed);
            }
        } else {
            files.insert(name.to_vec());
        }
        if special_fold(name) == ".git" {
            return Err(HistoryProblem::GitDirectory(oid));
        }
        canonical += if folder { 5 } else { 6 } + 1 + name.len() + 1 + 20;
        previous = Some((name.to_vec(), folder));
    }
    if canonical != size {
        return Err(malformed);
    }
    Ok(())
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
