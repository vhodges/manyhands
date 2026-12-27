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
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt::Display,
    fs, io,
    ops::Bound,
    path::Path,
    rc::Rc,
};

use git2::{Commit, ErrorClass, ErrorCode, ObjectType, Oid, Repository, Tree, TreeEntry};
use serde_yaml::Mapping;

use super::paths::special_fold;
use crate::canonical::{ItemId, front_matter};

/// What the checks count, so that a test can show a check's work follows the
/// entries it validates and not the routes to them or the number of
/// commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visit {
    /// Entries `diff_leaves` looks at.
    Walk,
    /// Entries the special-file check scans or compares.
    Special,
    /// Entries the other-tickets check scans or compares.
    Tickets,
    /// Pairs of a tree and its parents' trees the special-file check
    /// compares.
    Pairs,
    /// Trees the reader loads and parses, whatever for: each load counts one
    /// and its entries.
    Loads,
    /// Entries the CI check scans below a root entry, once per distinct tree.
    Ci,
    /// Root CI names the CI check compares, one per name, commit and parent
    /// it is compared with.
    CiNames,
    /// Children of a folder below a root name that the CI check copies and
    /// keeps.
    CiCopied,
    /// Questions `is_ancestor` asks libgit2's graph walk, each a walk of the
    /// history between its two commits.
    Graph,
    /// Commits a `reachable` walk reads.
    Commits,
}

/// Counts `n` entries visited by a check of `kind`; nothing outside tests.
pub(crate) fn visited(kind: Visit, n: usize) {
    #[cfg(test)]
    visits::add(kind, n);
    #[cfg(not(test))]
    let _ = (kind, n);
}

/// The test side of [`Visit`]: counts and limits per thread, so that rows of
/// one test see only their own run.
#[cfg(test)]
pub(crate) mod visits {
    use std::{cell::RefCell, collections::HashMap};

    use super::Visit;

    thread_local! {
        static COUNTS: RefCell<HashMap<&'static str, usize>> = RefCell::new(HashMap::new());
        static LIMITS: RefCell<Vec<(Visit, usize)>> = const { RefCell::new(Vec::new()) };
    }

    fn name(kind: Visit) -> &'static str {
        match kind {
            Visit::Walk => "walk",
            Visit::Special => "special",
            Visit::Tickets => "tickets",
            Visit::Pairs => "pairs",
            Visit::Loads => "loads",
            Visit::Ci => "ci",
            Visit::CiNames => "ci_names",
            Visit::CiCopied => "ci_copied",
            Visit::Graph => "graph",
            Visit::Commits => "commits",
        }
    }

    pub(super) fn add(kind: Visit, n: usize) {
        COUNTS.with(|counts| *counts.borrow_mut().entry(name(kind)).or_default() += n);
    }

    /// Forgets the counts, before a run.
    pub(crate) fn reset() {
        COUNTS.with(|counts| counts.borrow_mut().clear());
    }

    /// The entries visited so far.
    pub(crate) fn count(kind: Visit) -> usize {
        COUNTS.with(|counts| counts.borrow().get(name(kind)).copied().unwrap_or(0))
    }

    /// Asks that the run after this call visits at most `most` entries of
    /// `kind`; [`overruns`] says whether it did.
    pub(crate) fn limit(kind: Visit, most: usize) {
        LIMITS.with(|limits| limits.borrow_mut().push((kind, most)));
    }

    /// The limits the run passed, as lines, and forgets them.
    pub(crate) fn overruns() -> Vec<String> {
        let limits = LIMITS.with(|limits| std::mem::take(&mut *limits.borrow_mut()));
        limits
            .into_iter()
            .filter(|(kind, most)| count(*kind) > *most)
            .map(|(kind, most)| format!("visited {} {kind:?} entries, at most {most}", count(kind)))
            .collect()
    }
}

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
    /// A ticket file that is not a regular blob, not UTF-8, or whose front
    /// matter does not parse.
    TicketUnreadable,
    /// Two commits with no merge base: the first and the second.
    NoMergeBase(Oid, Oid),
    /// Two commits with more than one merge base.
    SeveralMergeBases(Oid, Oid),
    /// Something that cannot be read, with the reason.
    Unreadable(String),
}

impl HistoryProblem {
    /// The problem in plain words, for a reason an operator reads.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Grafts => "the clone has an info/grafts file".to_owned(),
            Self::Shallow => "the clone is shallow".to_owned(),
            Self::ReplaceRefs => "the clone has refs under refs/replace/".to_owned(),
            Self::Alternates => "the clone borrows objects from another repository".to_owned(),
            Self::CommitGraph => "the clone has a commit-graph file".to_owned(),
            Self::MissingObject(oid) => format!("the clone lacks the object {oid}"),
            Self::WrongObjectType(oid) => {
                format!("the object {oid} is not of the type its use needs")
            }
            Self::MalformedTree(oid) => format!("the tree {oid} is not well formed"),
            Self::GitDirectory(oid) => format!("the tree {oid} holds an entry that reads as .git"),
            Self::TooLarge(Some(oid)) => format!("the object {oid} is over its size bound"),
            Self::TooLarge(None) => "the history is over a size bound".to_owned(),
            Self::TicketUnreadable => "a ticket file cannot be read".to_owned(),
            Self::NoMergeBase(..) => "two commits have no merge base".to_owned(),
            Self::SeveralMergeBases(..) => "two commits have several merge bases".to_owned(),
            Self::Unreadable(reason) => {
                format!("the history cannot be read: {}", plain_text(reason))
            }
        }
    }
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
    /// New comments.
    pub(crate) new_comments: usize,
    /// A ticket or comment file the agent added or changed.
    pub(crate) item_bytes: usize,
    /// A changed `.md` file under `docs/`.
    pub(crate) document_bytes: usize,
    /// The bytes of the files the agent added or changed that the check
    /// parses, in all.
    pub(crate) parsed_bytes: usize,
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
    /// Paths held in snapshots, in all.
    pub(crate) snapshot_paths: usize,
    /// The bytes of those paths, in all.
    pub(crate) snapshot_bytes: usize,
}

impl Bounds {
    pub(crate) const DEFAULT: Bounds = Bounds {
        commit_bytes: 1024 * 1024,
        new_commits: 10_000,
        new_tickets: 100,
        new_comments: 1_000,
        item_bytes: 256 * 1024,
        document_bytes: 1024 * 1024,
        parsed_bytes: 64 * 1024 * 1024,
        tree_bytes: 16 * 1024 * 1024,
        distinct_trees: 1_000_000,
        entries_in_all: 20_000_000,
        bytes_in_all: 1024 * 1024 * 1024,
        depth: 128,
        path_bytes: 4096,
        snapshot_paths: 8_000_000,
        snapshot_bytes: 512 * 1024 * 1024,
    };
}

/// `text` without what a backend adds for programmers: git2's `; class=..;
/// code=..` suffix and an operating system's ` (os error N)`.
pub(crate) fn plain_text(text: &str) -> String {
    let mut plain = text.split("; class=").next().unwrap_or(text).to_owned();
    while let Some(start) = plain.find(" (os error ") {
        match plain[start..].find(')') {
            Some(end) => plain.replace_range(start..start + end + 1, ""),
            None => break,
        }
    }
    plain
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

/// How many trees a reader keeps loaded for its lookups.
const RECENT_TREES: usize = 4;

/// What a lookup took at a name of a tree: the entry's object and raw mode,
/// or none.
type Taken = Option<(Oid, i32)>;

/// Reads the objects of one check, each through its header first, for its
/// type and its size, and then its content.
pub(crate) struct Reader<'a> {
    repository: &'a Repository,
    bounds: Bounds,
    counters: RefCell<Counters>,
    /// The trees whose names, order and repeats a lookup has checked. Not a
    /// counter: a lookup counts toward no bound.
    looked_up: RefCell<HashSet<Oid>>,
    /// The entry a lookup took at a name of a tree: its object and raw mode,
    /// or none where the tree has no such entry. Only an answer from a tree
    /// that passed its checks and an entry that passed its own is kept, so
    /// that a tree is read for a name once, not once per lookup.
    taken: RefCell<HashMap<(Oid, Vec<u8>), Taken>>,
    /// The trees a lookup loaded last, most recent first, so that a run of
    /// lookups that each ask another name of one big tree (the tickets tree,
    /// once per ticket) parses it once. Only trees that passed the lookup's
    /// checks are kept, and no more than [`RECENT_TREES`].
    recent: RefCell<Vec<(Oid, Tree<'a>)>>,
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
    /// Bytes of the files the agent added or changed that the check parses.
    parsed: usize,
    /// The blobs whose size is in `parsed`, so that a blob is charged once
    /// by [`Reader::charge_parsed`].
    charged: HashSet<Oid>,
    /// The extent of each tree a walk has finished.
    extents: HashMap<Oid, Extent>,
    /// What each tree a snapshot has counted expands to (X-4).
    leaves: HashMap<Oid, Rc<Leaves>>,
    /// Paths held by the check's snapshots so far, and their bytes.
    held_paths: usize,
    held_bytes: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(repository: &'a Repository, bounds: Bounds) -> Reader<'a> {
        Reader {
            repository,
            bounds,
            counters: RefCell::new(Counters::default()),
            looked_up: RefCell::new(HashSet::new()),
            taken: RefCell::new(HashMap::new()),
            recent: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn repository(&self) -> &'a Repository {
        self.repository
    }

    /// The paths the check's snapshots hold so far, and their bytes.
    pub(crate) fn held(&self) -> (usize, usize) {
        let counters = self.counters.borrow();
        (counters.held_paths, counters.held_bytes)
    }

    /// Counts `n` names a check is about to compare toward K-3's tree
    /// entries in all, beside the entries validated (Cycle 05 decision 10),
    /// before it compares them: past the bound the check is `TooLarge`, with
    /// no object to name.
    pub(crate) fn count_compared(&self, n: usize) -> Result<(), HistoryProblem> {
        let mut counters = self.counters.borrow_mut();
        match counters.entries.checked_add(n) {
            Some(total) if total <= self.bounds.entries_in_all => {
                counters.entries = total;
                Ok(())
            }
            _ => Err(HistoryProblem::TooLarge(None)),
        }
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

    /// The content of the blob `oid`: its type is a blob and its size within
    /// `limit` before it is read. A file the agent added or changed that the
    /// check parses is `parsed`: its size counts toward the parsed-bytes
    /// budget, and one that passes it refuses before it is read. The charge is
    /// made on every such call, without a look at what was charged before, so
    /// a blob read twice as `parsed` counts twice: this fails closed (a
    /// refusal where the bound would not have been passed), and the blob is
    /// recorded as charged for [`Reader::charge_parsed`].
    pub(crate) fn blob(
        &self,
        oid: Oid,
        limit: usize,
        parsed: bool,
    ) -> Result<Vec<u8>, HistoryProblem> {
        let (size, kind) = self.header(oid)?;
        if kind != ObjectType::Blob {
            return Err(HistoryProblem::WrongObjectType(oid));
        }
        if size > limit {
            return Err(HistoryProblem::TooLarge(Some(oid)));
        }
        if parsed {
            let mut counters = self.counters.borrow_mut();
            match counters.parsed.checked_add(size) {
                Some(total) if total <= self.bounds.parsed_bytes => counters.parsed = total,
                _ => return Err(HistoryProblem::TooLarge(Some(oid))),
            }
            counters.charged.insert(oid);
        }
        let blob = self
            .repository
            .find_blob(oid)
            .map_err(|error| match error.code() {
                ErrorCode::NotFound => HistoryProblem::MissingObject(oid),
                _ => unreadable(error),
            })?;
        Ok(blob.content().to_vec())
    }

    /// Charges the size of the blob `oid`, which a check is about to read as
    /// a ticket file of a commit it parses, to the parsed-bytes budget, once
    /// per check: a blob already charged, by this function or by an earlier
    /// [`Reader::blob`] read as `parsed`, costs nothing more here (`blob`
    /// itself does not look, and charges again). Past the budget the check is
    /// `TooLarge`, naming the blob, before it is read.
    pub(crate) fn charge_parsed(&self, oid: Oid) -> Result<(), HistoryProblem> {
        let charged = self.counters.borrow().charged.contains(&oid);
        if charged {
            return Ok(());
        }
        let (size, kind) = self.header(oid)?;
        if kind != ObjectType::Blob {
            return Err(HistoryProblem::WrongObjectType(oid));
        }
        let mut counters = self.counters.borrow_mut();
        match counters.parsed.checked_add(size) {
            Some(total) if total <= self.bounds.parsed_bytes => {
                counters.parsed = total;
                counters.charged.insert(oid);
                Ok(())
            }
            _ => Err(HistoryProblem::TooLarge(Some(oid))),
        }
    }

    /// The header of the commit `oid` as stored, from its first byte to the
    /// blank line that ends it, which libgit2's parse does not show whole: it
    /// reads the first `author` and `committer` line and stops a name at a
    /// NUL. The commit's type and size are checked from its header first.
    pub(crate) fn commit_header(&self, oid: Oid) -> Result<Vec<u8>, HistoryProblem> {
        let (size, kind) = self.header(oid)?;
        if kind != ObjectType::Commit {
            return Err(HistoryProblem::WrongObjectType(oid));
        }
        if size > self.bounds.commit_bytes {
            return Err(HistoryProblem::TooLarge(Some(oid)));
        }
        let odb = self.repository.odb().map_err(unreadable)?;
        let object = odb.read(oid).map_err(|error| match error.code() {
            ErrorCode::NotFound => HistoryProblem::MissingObject(oid),
            _ => unreadable(error),
        })?;
        let data = object.data();
        let end = data
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .map_or(data.len(), |at| at + 1);
        Ok(data[..end].to_vec())
    }

    /// The content limit of a ticket or comment file.
    pub(crate) fn item_bytes(&self) -> usize {
        self.bounds.item_bytes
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
        check_names(oid, &tree)?;
        check_entries(oid, &tree, size)?;
        for entry in tree.iter() {
            self.check_entry_type(&entry)?;
        }
        self.counters.borrow_mut().validated.insert(oid);
        Ok(tree)
    }

    /// `find_tree`, its failures named: a parse failure is a malformed tree.
    fn read_tree(&self, oid: Oid) -> Result<Tree<'a>, HistoryProblem> {
        let tree = self.repository.find_tree(oid).map_err(|error| {
            match (error.code(), error.class()) {
                (ErrorCode::NotFound, _) => HistoryProblem::MissingObject(oid),
                // libgit2 reports a tree it cannot parse in the tree class.
                (_, ErrorClass::Tree) => HistoryProblem::MalformedTree(oid),
                _ => unreadable(error),
            }
        })?;
        // libgit2 keeps only small trees in its cache: a tree read again is
        // parsed again, entry by entry.
        visited(Visit::Loads, 1 + tree.len());
        Ok(tree)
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

/// The first pass of K-2, which a lookup shares with [`Reader::tree`]: each
/// name not empty, not `.` or `..`, without `/` or `\\`, the names in Git's
/// order (a folder's name compared as if it ended in `/`) and none twice, a
/// file and a folder of one name included. Modes matter here only as far as
/// they say whether an entry is a folder.
fn check_names(oid: Oid, tree: &Tree<'_>) -> Result<(), HistoryProblem> {
    let malformed = HistoryProblem::MalformedTree(oid);
    let mut files: HashSet<Vec<u8>> = HashSet::new();
    let mut previous: Option<(Vec<u8>, bool)> = None;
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
        let folder = entry.filemode_raw() == FOLDER;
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
        previous = Some((name.to_vec(), folder));
    }
    Ok(())
}

/// The rest of K-2 for one tree, from its entries alone: the five modes, no
/// name Git's file systems read as `.git`, and the bytes Git writes, so that a
/// mode written `+100644` or `0100644`, which libgit2 reads as `100644`, is
/// refused. `size` is the tree object's size. Only [`Reader::tree`] checks
/// these.
fn check_entries(oid: Oid, tree: &Tree<'_>, size: usize) -> Result<(), HistoryProblem> {
    let mut canonical = 0usize;
    for entry in tree.iter() {
        let name = entry.name_bytes();
        let mode = entry.filemode_raw();
        if !is_known_mode(mode) {
            return Err(HistoryProblem::MalformedTree(oid));
        }
        if special_fold(name) == ".git" {
            return Err(HistoryProblem::GitDirectory(oid));
        }
        canonical += if mode == FOLDER { 5 } else { 6 } + 1 + name.len() + 1 + 20;
    }
    if canonical != size {
        return Err(HistoryProblem::MalformedTree(oid));
    }
    Ok(())
}

/// Whether `mode` is one of the five Git writes.
fn is_known_mode(mode: i32) -> bool {
    matches!(mode, FOLDER | 0o100644 | 0o100755 | 0o120000 | SUBMODULE)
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
    visited(Visit::Graph, 1);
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
        visited(Visit::Commits, 1);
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

/// A path's version at a commit: the object ID and the raw mode of its
/// entry. A path with none is absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Version {
    pub(crate) id: Oid,
    pub(crate) mode: u32,
}

/// A commit's whole tree as a map from path to version: files, links and
/// submodule entries only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) paths: BTreeMap<Vec<u8>, Version>,
}

impl Snapshot {
    pub(crate) fn get(&self, path: &[u8]) -> Option<Version> {
        self.paths.get(path).copied()
    }
}

/// What merging two versions of a path over their base makes of it (K-6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Merged {
    /// The path is in neither.
    Absent,
    /// The path's version in the merge.
    Version(Version),
    /// Both changed it, or a file is against a folder.
    Conflict,
}

/// The decision of K-6 for one path, from its version in the base and in the
/// two sides: the other side's when this one is unchanged, this one's when
/// the other is unchanged or the same, a conflict otherwise. A file against a
/// folder is not seen here: [`merge_paths`] sees it.
pub(crate) fn merge_path(
    base: Option<Version>,
    ours: Option<Version>,
    theirs: Option<Version>,
) -> Merged {
    let chosen = if ours == base {
        theirs
    } else if theirs == base || theirs == ours {
        ours
    } else {
        return Merged::Conflict;
    };
    chosen.map_or(Merged::Absent, Merged::Version)
}

/// The merge of `ours` and `theirs` over `base`, path by path (K-6): every
/// path that is not absent from it, in path order. Where one side has a file
/// (a non-folder version) at a path and the other side has a path below it,
/// that path is a conflict, whatever the base holds and whether or not the
/// file side changed it, and so is every path below it on either side: no
/// tree holds both. Each side is probed once per path with a range query on
/// the other, so the merge is O(N log N).
pub(crate) fn merge_paths(
    base: &Snapshot,
    ours: &Snapshot,
    theirs: &Snapshot,
) -> BTreeMap<Vec<u8>, Merged> {
    let paths: BTreeSet<&Vec<u8>> = base
        .paths
        .keys()
        .chain(ours.paths.keys())
        .chain(theirs.paths.keys())
        .collect();
    let mut merged = BTreeMap::new();
    for path in paths {
        match merge_path(base.get(path), ours.get(path), theirs.get(path)) {
            Merged::Absent => {}
            other => {
                merged.insert(path.clone(), other);
            }
        }
    }
    let mut clashes: BTreeSet<Vec<u8>> = BTreeSet::new();
    for (file_side, folder_side) in [(ours, theirs), (theirs, ours)] {
        for path in file_side.paths.keys() {
            let mut folder = path.clone();
            folder.push(b'/');
            let below = folder_side
                .paths
                .range::<[u8], _>((Bound::Included(folder.as_slice()), Bound::Unbounded))
                .take_while(|(other, _)| other.starts_with(&folder));
            let mut found = false;
            for (other, _) in below {
                clashes.insert(other.clone());
                found = true;
            }
            if found {
                clashes.insert(path.clone());
            }
        }
    }
    for path in clashes {
        merged.insert(path, Merged::Conflict);
    }
    merged
}

/// What a tree expands to in a snapshot (X-4).
struct Leaves {
    /// The paths below it (files, links and submodule entries, a folder named
    /// k times counting k times), saturating one past the paths bound.
    count: usize,
    /// The bytes of those paths below it, saturating one past the bytes bound.
    bytes: usize,
    /// For a tree with an empty folder in it: its other entries.
    stored: Option<Stored>,
}

/// Entries kept so that a snapshot can walk them without reading their tree
/// again: the names in one buffer, each entry's end in it, its mode and ID.
struct Stored {
    names: Vec<u8>,
    entries: Vec<(u32, u32, Oid)>,
}

/// The one commit that is the merge base of `a` and `b` (K-4). Both commits
/// are read first, through the reader: libgit2 reports a commit it cannot
/// read deeper in the history as a generic error and a missing base as
/// `NotFound`, and picks one of several bases by commit time, which a worker
/// chooses.
pub(crate) fn merge_base(reader: &Reader<'_>, a: Oid, b: Oid) -> Result<Oid, HistoryProblem> {
    reader.commit(a)?;
    reader.commit(b)?;
    match reader.repository.merge_bases(a, b) {
        Ok(bases) => match bases.as_ref() {
            [base] => Ok(*base),
            [] => Err(HistoryProblem::NoMergeBase(a, b)),
            _ => Err(HistoryProblem::SeveralMergeBases(a, b)),
        },
        Err(error) if error.code() == ErrorCode::NotFound => Err(HistoryProblem::NoMergeBase(a, b)),
        Err(error) => Err(unreadable(error)),
    }
}

/// The snapshot of `commit`, counted toward the check's bounds (K-3, X-4).
///
/// The commit's trees go through the reader first. Then the tree's leaf
/// count and byte total, which the reader keeps for each distinct tree, say
/// what the snapshot will hold: it refuses `TooLarge`, naming the root tree,
/// before it enumerates anything when those and what the check holds already
/// pass a bound. The walk after that never enters a folder that holds no path,
/// and reads a tree with an empty folder in it from the entries stored for it.
pub(crate) fn snapshot(reader: &Reader<'_>, commit: Oid) -> Result<Snapshot, HistoryProblem> {
    let root = reader.commit(commit)?.tree_id();
    reader.check_trees(root)?;
    let leaves = reader.leaves(root)?;
    let (held_paths, held_bytes) = reader.held();
    if leaves.count.saturating_add(held_paths) > reader.bounds.snapshot_paths
        || leaves.bytes.saturating_add(held_bytes) > reader.bounds.snapshot_bytes
    {
        return Err(HistoryProblem::TooLarge(Some(root)));
    }
    let mut taken = Snapshot::default();
    let mut path: Vec<u8> = Vec::new();
    let mut stack = vec![Level {
        oid: root,
        source: Source::of(reader, root, &leaves)?,
        next: 0,
        prefix: 0,
    }];
    while let Some(top) = stack.len().checked_sub(1) {
        let level = &mut stack[top];
        path.truncate(level.prefix);
        let Some((mode, id)) = level.source.entry(level.next, &mut path) else {
            stack.pop();
            continue;
        };
        level.next += 1;
        if mode == FOLDER as u32 {
            let child = reader.known_leaves(id)?;
            if child.count == 0 {
                continue;
            }
            let source = Source::of(reader, id, &child)?;
            path.push(b'/');
            let prefix = path.len();
            let oid = id;
            stack.push(Level {
                oid,
                source,
                next: 0,
                prefix,
            });
        } else {
            reader.hold(level.oid, path.len())?;
            taken.paths.insert(path.clone(), Version { id, mode });
        }
    }
    Ok(taken)
}

/// A tree on the route of a [`snapshot`] walk.
struct Level<'a> {
    oid: Oid,
    source: Source<'a>,
    next: usize,
    /// The bytes of path before this tree's entry names.
    prefix: usize,
}

/// Where a snapshot reads a tree's entries from.
enum Source<'a> {
    /// The entries stored for a tree with an empty folder in it.
    Stored(Rc<Leaves>),
    /// The tree, read.
    Read(Tree<'a>),
}

impl<'a> Source<'a> {
    fn of(
        reader: &Reader<'a>,
        oid: Oid,
        leaves: &Rc<Leaves>,
    ) -> Result<Source<'a>, HistoryProblem> {
        if leaves.stored.is_some() {
            Ok(Source::Stored(Rc::clone(leaves)))
        } else {
            Ok(Source::Read(reader.tree(oid)?))
        }
    }

    /// The `index`th entry: its name appended to `path`, its raw mode and
    /// object.
    fn entry(&self, index: usize, path: &mut Vec<u8>) -> Option<(u32, Oid)> {
        match self {
            Source::Stored(leaves) => {
                let stored = leaves.stored.as_ref()?;
                let &(end, mode, id) = stored.entries.get(index)?;
                let start = match index.checked_sub(1) {
                    Some(before) => stored.entries[before].0 as usize,
                    None => 0,
                };
                path.extend_from_slice(&stored.names[start..end as usize]);
                Some((mode, id))
            }
            Source::Read(tree) => {
                let entry = tree.get(index)?;
                path.extend_from_slice(entry.name_bytes());
                Some((entry.filemode_raw() as u32, entry.id()))
            }
        }
    }
}

impl<'a> Reader<'a> {
    /// What a validated tree expands to in a snapshot, from `root` down, each
    /// distinct tree once: for each tree its path count and byte total, with
    /// a folder named k times counting k times, saturating one past the
    /// bounds; and, for a tree with an empty folder in it, its other entries.
    /// `check_trees` has been through `root`: the walk is a stack as deep as
    /// the depth bound.
    fn leaves(&self, root: Oid) -> Result<Rc<Leaves>, HistoryProblem> {
        if let Some(known) = self.counters.borrow().leaves.get(&root) {
            return Ok(Rc::clone(known));
        }
        struct Frame<'t> {
            oid: Oid,
            tree: Tree<'t>,
            next: usize,
        }
        let mut stack = vec![Frame {
            oid: root,
            tree: self.tree(root)?,
            next: 0,
        }];
        while let Some(top) = stack.len().checked_sub(1) {
            let frame = &mut stack[top];
            let next = frame.tree.get(frame.next).map(|entry| {
                let id = entry.id();
                (id, entry.filemode_raw() == FOLDER)
            });
            if let Some((id, folder)) = next {
                frame.next += 1;
                if folder && !self.counters.borrow().leaves.contains_key(&id) {
                    let tree = self.tree(id)?;
                    stack.push(Frame {
                        oid: id,
                        tree,
                        next: 0,
                    });
                }
            } else if let Some(done) = stack.pop() {
                let leaves = self.expand(&done.tree)?;
                self.counters
                    .borrow_mut()
                    .leaves
                    .insert(done.oid, Rc::new(leaves));
            }
        }
        self.known_leaves(root)
    }

    /// The leaves of a tree the walk has finished.
    fn known_leaves(&self, oid: Oid) -> Result<Rc<Leaves>, HistoryProblem> {
        self.counters
            .borrow()
            .leaves
            .get(&oid)
            .map(Rc::clone)
            .ok_or_else(|| unreadable("a tree's leaves were not counted"))
    }

    /// One tree's leaves from its entries and its children's leaves. A folder
    /// child with none counted is `Unreadable` (D-15): every folder child of
    /// a finished tree has them, and a child taken for empty would drop its
    /// subtree from a snapshot.
    fn expand(&self, tree: &Tree<'_>) -> Result<Leaves, HistoryProblem> {
        let paths_cap = self.bounds.snapshot_paths.saturating_add(1);
        let bytes_cap = self.bounds.snapshot_bytes.saturating_add(1);
        let counters = self.counters.borrow();
        let (mut count, mut bytes) = (0usize, 0usize);
        let mut has_empty = false;
        for entry in tree.iter() {
            let name = entry.name_bytes().len();
            if entry.filemode_raw() == FOLDER {
                let Some(child) = counters.leaves.get(&entry.id()) else {
                    return Err(unreadable("a tree's leaves were not counted"));
                };
                has_empty |= child.count == 0;
                count = count.saturating_add(child.count);
                bytes = bytes
                    .saturating_add(child.count.saturating_mul(name + 1))
                    .saturating_add(child.bytes);
            } else {
                count = count.saturating_add(1);
                bytes = bytes.saturating_add(name);
            }
            count = count.min(paths_cap);
            bytes = bytes.min(bytes_cap);
        }
        let stored = has_empty.then(|| {
            let mut names = Vec::new();
            let mut entries = Vec::new();
            for entry in tree.iter() {
                let empty = entry.filemode_raw() == FOLDER
                    && counters
                        .leaves
                        .get(&entry.id())
                        .is_some_and(|child| child.count == 0);
                if empty {
                    continue;
                }
                names.extend_from_slice(entry.name_bytes());
                entries.push((names.len() as u32, entry.filemode_raw() as u32, entry.id()));
            }
            Stored { names, entries }
        });
        Ok(Leaves {
            count,
            bytes,
            stored,
        })
    }

    /// Takes one path of `bytes` bytes into what the check's snapshots hold;
    /// past a bound it refuses, naming `tree`.
    fn hold(&self, tree: Oid, bytes: usize) -> Result<(), HistoryProblem> {
        let mut counters = self.counters.borrow_mut();
        let paths = counters.held_paths.checked_add(1);
        let total = counters.held_bytes.checked_add(bytes);
        match (paths, total) {
            (Some(paths), Some(total))
                if paths <= self.bounds.snapshot_paths && total <= self.bounds.snapshot_bytes =>
            {
                counters.held_paths = paths;
                counters.held_bytes = total;
                Ok(())
            }
            _ => Err(HistoryProblem::TooLarge(Some(tree))),
        }
    }
}

impl<'a> Reader<'a> {
    /// A tree a lookup meets: its type and its size within the bound come from
    /// its header, and its names, order and repeats are checked once per
    /// reader (a tree [`Reader::tree`] validated has passed them already).
    /// Nothing is counted, and only a tree that passed is remembered.
    fn lookup_tree(&self, oid: Oid) -> Result<Tree<'a>, HistoryProblem> {
        {
            let mut recent = self.recent.borrow_mut();
            if let Some(index) = recent.iter().position(|(kept, _)| *kept == oid) {
                let found = recent.remove(index);
                let tree = found.1.clone();
                recent.insert(0, found);
                return Ok(tree);
            }
        }
        let (size, kind) = self.header(oid)?;
        if kind != ObjectType::Tree {
            return Err(HistoryProblem::WrongObjectType(oid));
        }
        if size > self.bounds.tree_bytes {
            return Err(HistoryProblem::TooLarge(Some(oid)));
        }
        let tree = self.read_tree(oid)?;
        let known = self.looked_up.borrow().contains(&oid)
            || self.counters.borrow().validated.contains(&oid);
        if !known {
            check_names(oid, &tree)?;
            self.looked_up.borrow_mut().insert(oid);
        }
        let mut recent = self.recent.borrow_mut();
        recent.insert(0, (oid, tree.clone()));
        recent.truncate(RECENT_TREES);
        Ok(tree)
    }

    /// The entry named `name` in `tree`, taken by a lookup: its object and
    /// raw mode, after its mode (one of the five) and its object's type are
    /// judged. [`Reader::taken`] remembers the answer, so they are judged once
    /// per tree and name. A name holding NUL is in no tree, and
    /// `get_name_bytes` would panic on it.
    fn take(&self, tree: &Tree<'_>, name: &[u8]) -> Result<Option<(Oid, i32)>, HistoryProblem> {
        if name.contains(&0) {
            return Ok(None);
        }
        let Some(entry) = tree.get_name_bytes(name) else {
            return Ok(None);
        };
        if !is_known_mode(entry.filemode_raw()) {
            return Err(HistoryProblem::MalformedTree(tree.id()));
        }
        self.check_entry_type(&entry)?;
        Ok(Some((entry.id(), entry.filemode_raw())))
    }
}

impl Reader<'_> {
    /// The entry named `name` in the tree `tree`, as [`Reader::take`] gives
    /// it, remembered per tree and name: the tree is read, and its names
    /// checked, when its name is first asked for, so a run of lookups through
    /// the same trees (every commit of a chain shares most of its trees)
    /// parses each tree once per name asked of it. A failure is not
    /// remembered.
    fn taken(&self, tree: Oid, name: &[u8]) -> Result<Taken, HistoryProblem> {
        let key = (tree, name.to_vec());
        if let Some(answer) = self.taken.borrow().get(&key) {
            return Ok(*answer);
        }
        let loaded = self.lookup_tree(tree)?;
        let answer = self.take(&loaded, name)?;
        self.taken.borrow_mut().insert(key, answer);
        Ok(answer)
    }
}

/// The version of `path` (slash-separated, no leading slash) at `commit`: its
/// entry's object and raw mode, or `None` when no entry is there, a file in
/// the way included. The path is walked a level at a time (R-15): each tree
/// on it is checked for names, order and repeats, and the entry taken at each
/// level for its mode and its object's type; the tree-size bound applies from
/// the header. A lookup counts toward no other bound: the approval check reads
/// a path at every commit back to the first (R-9), and a tree's other
/// entries are not its concern, so a legacy mode beside the entry taken does
/// not void it.
pub(crate) fn lookup(
    reader: &Reader<'_>,
    commit: Oid,
    path: &[u8],
) -> Result<Option<Version>, HistoryProblem> {
    let mut tree = reader.commit(commit)?.tree_id();
    let mut parts = path.split(|byte| *byte == b'/').peekable();
    while let Some(part) = parts.next() {
        let Some((id, mode)) = reader.taken(tree, part)? else {
            return Ok(None);
        };
        if parts.peek().is_none() {
            return Ok(Some(Version {
                id,
                mode: mode as u32,
            }));
        }
        if mode != FOLDER {
            return Ok(None);
        }
        tree = id;
    }
    Ok(None)
}

/// A ticket's `ticket.md` at `commit`, as raw front matter: `Ok(None)` when
/// the file is absent, `TooLarge` over its size bound, `TicketUnreadable` when
/// it is not a regular blob (mode `100644` or `100755`: a status has no mode
/// condition, K-17), not UTF-8, or its front matter does not parse.
pub(crate) fn ticket_front_matter(
    reader: &Reader<'_>,
    commit: Oid,
    ticket: &ItemId,
) -> Result<Option<Mapping>, HistoryProblem> {
    let path = format!(".manyhands/tickets/{ticket}/ticket.md");
    let Some(version) = lookup(reader, commit, path.as_bytes())? else {
        return Ok(None);
    };
    read_front_matter(reader, version).map(Some)
}

/// Whether a mode is a regular blob's: `100644` or `100755` (a status has no
/// mode condition, K-17; P-3). The one copy: the guard and the approval
/// check's merge use it too.
pub(crate) fn is_regular(mode: u32) -> bool {
    matches!(mode, 0o100644 | 0o100755)
}

/// The raw front matter of the ticket file `version`: `TicketUnreadable`
/// when it is not a regular blob, not UTF-8 or its front matter does not
/// parse, `TooLarge` when the blob is over its size bound.
fn read_front_matter(reader: &Reader<'_>, version: Version) -> Result<Mapping, HistoryProblem> {
    if !is_regular(version.mode) {
        return Err(HistoryProblem::TicketUnreadable);
    }
    let bytes = reader.blob(version.id, reader.bounds.item_bytes, false)?;
    let text = String::from_utf8(bytes).map_err(|_| HistoryProblem::TicketUnreadable)?;
    front_matter(&text).ok_or(HistoryProblem::TicketUnreadable)
}

/// The statuses of ticket files already read, by blob ID: a file that is
/// the same blob in many commits is read and parsed once.
pub(crate) type StatusMemo = HashMap<Oid, Option<Rc<str>>>;

/// The ticket's status at `commit` (K-17): the `status` of its `ticket.md`
/// as a string, or none when the file is absent, not a regular blob (mode
/// `100644` or `100755`), over its size bound, not UTF-8, without parseable
/// front matter or without a string `status`. Only the file's own faults read
/// as none: a tree on the path that cannot be read, or a missing or
/// wrong-type object, is an error. The answer is memoised by blob ID, after
/// the mode test, so that a symbolic link to a blob is not read as the
/// blob's status.
pub(crate) fn ticket_status(
    reader: &Reader<'_>,
    commit: Oid,
    ticket: &ItemId,
    memo: &mut StatusMemo,
) -> Result<Option<Rc<str>>, HistoryProblem> {
    let path = format!(".manyhands/tickets/{ticket}/ticket.md");
    let Some(version) = lookup(reader, commit, path.as_bytes())? else {
        return Ok(None);
    };
    if !is_regular(version.mode) {
        return Ok(None);
    }
    if let Some(known) = memo.get(&version.id) {
        return Ok(known.clone());
    }
    let status = match read_front_matter(reader, version) {
        Ok(front) => status_of(&front).map(Rc::from),
        Err(HistoryProblem::TooLarge(_) | HistoryProblem::TicketUnreadable) => None,
        Err(other) => return Err(other),
    };
    memo.insert(version.id, status.clone());
    Ok(status)
}

/// The `status` of raw front matter: its value as a string, read through a
/// YAML tag as `parse_item` reads it (R-21); none when it is not a string.
pub(crate) fn status_of(front: &Mapping) -> Option<String> {
    front.get("status")?.as_str().map(str::to_owned)
}
