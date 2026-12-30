//! The pack a worker returns (K-9): the objects it holds, written as whole
//! objects only, and the scan the dispatcher makes of every entry before
//! libgit2 indexes the file.
//!
//! libgit2's pack builder always writes deltas and its indexer accepts every
//! kind of them, so the worker writes its own pack ([`write_pack`]: version 2,
//! each object deflated whole, a SHA-1 trailer) from the objects
//! [`objects_to_return`] chooses, and [`scan_pack`] refuses a delta, a size
//! over a bound and a malformed stream in what comes back, whoever wrote it.
//!
//! The module compiles on every platform: nothing in it needs Unix.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use git2::{ObjectType, Oid, Reference, Repository};
use sha1::{Digest, Sha1};

use super::{ExchangeBounds, ExchangeRefusal};

/// The deepest tree [`objects_to_return`] walks: a root is at depth 1.
const MAX_DEPTH: usize = 128;

/// The bytes of a pack's header and of its trailer.
const HEADER: usize = 12;
const TRAILER: u64 = 20;

/// The longest a pack entry's type and size header may be.
const ENTRY_HEADER: usize = 10;

/// The size of the scan's input buffer and of its output buffer.
const BUFFER: usize = 64 * 1024;

/// What of a worker's own making stops it returning anything: the worker's
/// fault, not the host's. A closed list; none of it is ever shown as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerFault {
    /// A branch name that is not a valid ref name in UTF-8.
    BadName,
    /// A tree nested deeper than the bound.
    TreeTooDeep,
    /// An object, a branch or a commit that cannot be read.
    Unreadable,
    /// More objects than the bound.
    TooManyObjects,
    /// An object over the per-object bound.
    ObjectTooLarge,
    /// The objects together are over the inflated bound.
    InflatedTooLarge,
    /// The pack is longer than the limit.
    PackTooLarge,
    /// The clone's `.git` holds what libgit2 must not read: a special file, a
    /// link, a file that changes history or configuration that includes
    /// another file.
    UnsafeClone,
}

impl WorkerFault {
    /// The fault's code, in snake case.
    pub fn code(self) -> &'static str {
        match self {
            Self::BadName => "bad_name",
            Self::TreeTooDeep => "tree_too_deep",
            Self::Unreadable => "unreadable",
            Self::TooManyObjects => "too_many_objects",
            Self::ObjectTooLarge => "object_too_large",
            Self::InflatedTooLarge => "inflated_too_large",
            Self::PackTooLarge => "pack_too_large",
            Self::UnsafeClone => "unsafe_clone",
        }
    }
}

impl fmt::Display for WorkerFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for WorkerFault {}

/// Why [`write_pack`] did not finish.
#[derive(Debug)]
pub enum PackError {
    /// The worker's own doing: an unreadable object, a pack over the limit.
    Fault(WorkerFault),
    /// Writing to `out` failed.
    Io(io::Error),
}

impl fmt::Display for PackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fault(fault) => write!(formatter, "worker fault: {fault}"),
            Self::Io(error) => write!(formatter, "writing failed: {:?}", error.kind()),
        }
    }
}

impl std::error::Error for PackError {}

/// Whether `name` is a ref name Git accepts, in UTF-8, with no NUL.
fn valid_name(name: &[u8]) -> bool {
    match std::str::from_utf8(name) {
        Ok(text) => !text.contains('\0') && Reference::is_valid_name(text),
        Err(_) => false,
    }
}

fn unreadable<E>(_: E) -> WorkerFault {
    WorkerFault::Unreadable
}

/// What [`objects_to_return`] has chosen so far, and what it may still add.
struct Chosen<'a> {
    odb: git2::Odb<'a>,
    bounds: &'a ExchangeBounds,
    objects: Vec<Oid>,
    inflated: u64,
}

impl Chosen<'_> {
    /// Adds `oid`, after the bounds on the count and the sizes.
    fn add(&mut self, oid: Oid) -> Result<(), WorkerFault> {
        if self.objects.len() as u64 >= u64::from(self.bounds.pack_objects) {
            return Err(WorkerFault::TooManyObjects);
        }
        let (size, _) = self.odb.read_header(oid).map_err(unreadable)?;
        let size = size as u64;
        if size > self.bounds.object_bytes {
            return Err(WorkerFault::ObjectTooLarge);
        }
        self.inflated = self.inflated.saturating_add(size);
        if self.inflated > self.bounds.inflated_bytes {
            return Err(WorkerFault::InflatedTooLarge);
        }
        self.objects.push(oid);
        Ok(())
    }
}

/// One tree of [`check_height`]'s walk: its subtrees, how many are done, and
/// the height so far (a tree with no subtree is 1).
struct Frame {
    oid: Oid,
    children: Vec<Oid>,
    next: usize,
    height: usize,
}

impl Frame {
    /// Opens the tree `oid`, after reading its header: a tree over `limit`
    /// bytes is refused before it is inflated.
    fn open(clone: &Repository, oid: Oid, limit: u64) -> Result<Self, WorkerFault> {
        let (size, _) = clone
            .odb()
            .and_then(|odb| odb.read_header(oid))
            .map_err(unreadable)?;
        if size as u64 > limit {
            return Err(WorkerFault::ObjectTooLarge);
        }
        let tree = clone.find_tree(oid).map_err(unreadable)?;
        let mut children = Vec::new();
        for entry in tree.iter() {
            match entry.kind() {
                Some(ObjectType::Tree) => children.push(entry.id()),
                // A blob, or a gitlink, which names a commit elsewhere.
                Some(ObjectType::Blob | ObjectType::Commit) => {}
                _ => return Err(WorkerFault::Unreadable),
            }
        }
        Ok(Self {
            oid,
            children,
            next: 0,
            height: 1,
        })
    }
}

/// Checks that the tree `root` is no more than 128 levels deep, wherever a
/// subtree it holds is shared with another route, iteratively. Each tree's
/// height is kept in `heights`, so a tree met again, at any depth, is judged
/// by its height and is not walked twice. A tree over `limit` bytes is refused
/// from its header, before it is read.
fn check_height(
    clone: &Repository,
    root: Oid,
    heights: &mut HashMap<Oid, usize>,
    limit: u64,
) -> Result<(), WorkerFault> {
    if heights.contains_key(&root) {
        return Ok(());
    }
    let mut stack = vec![Frame::open(clone, root, limit)?];
    while let Some(frame) = stack.last_mut() {
        if let Some(child) = frame.children.get(frame.next).copied() {
            frame.next += 1;
            // The child's depth: the root is at depth 1.
            let depth = stack.len() + 1;
            match heights.get(&child).copied() {
                Some(height) if depth + height - 1 > MAX_DEPTH => {
                    return Err(WorkerFault::TreeTooDeep);
                }
                Some(height) => {
                    let frame = stack.last_mut().expect("the frame is on the stack");
                    frame.height = frame.height.max(height + 1);
                }
                None if depth > MAX_DEPTH => return Err(WorkerFault::TreeTooDeep),
                None => stack.push(Frame::open(clone, child, limit)?),
            }
        } else {
            let done = stack.pop().expect("a frame was last");
            heights.insert(done.oid, done.height);
            if let Some(parent) = stack.last_mut() {
                parent.height = parent.height.max(done.height + 1);
            }
        }
    }
    Ok(())
}

/// Walks the trees and blobs under `root`, iteratively; the tree's depth has
/// been checked by [`check_height`]. A tree or blob in `skip` or already in
/// `seen` is passed over, a subtree whole; each other is put in `seen` and
/// given to `emit`. Gitlinks are skipped.
fn walk_tree(
    clone: &Repository,
    root: Oid,
    skip: &HashSet<Oid>,
    seen: &mut HashSet<Oid>,
    emit: &mut dyn FnMut(Oid) -> Result<(), WorkerFault>,
) -> Result<(), WorkerFault> {
    let mut stack = vec![root];
    while let Some(oid) = stack.pop() {
        if skip.contains(&oid) || !seen.insert(oid) {
            continue;
        }
        emit(oid)?;
        let tree = clone.find_tree(oid).map_err(unreadable)?;
        for entry in tree.iter() {
            match entry.kind() {
                Some(ObjectType::Tree) => stack.push(entry.id()),
                Some(ObjectType::Blob) => {
                    let id = entry.id();
                    if !skip.contains(&id) && seen.insert(id) {
                        emit(id)?;
                    }
                }
                // A gitlink names a commit of another repository.
                Some(ObjectType::Commit) => {}
                _ => return Err(WorkerFault::Unreadable),
            }
        }
    }
    Ok(())
}

/// The objects a worker returns for its branches: for each tip that is a
/// commit, the commits a revwalk reaches with every `given` hidden, each with
/// its tree's trees and blobs that the given commits' trees do not hold; a tip
/// that is not a commit is its own object. Each name is checked as a ref name
/// in UTF-8. A fault is a name that is not valid, a tree deeper than 128, an
/// object that cannot be read, more objects than `pack_objects`, an object
/// over `object_bytes` or a total over `inflated_bytes`.
pub fn objects_to_return(
    clone: &Repository,
    tips: &[(Vec<u8>, Oid)],
    given: &[Oid],
    bounds: &ExchangeBounds,
) -> Result<Vec<Oid>, WorkerFault> {
    if tips.iter().any(|(name, _)| !valid_name(name)) {
        return Err(WorkerFault::BadName);
    }
    let mut chosen = Chosen {
        odb: clone.odb().map_err(unreadable)?,
        bounds,
        objects: Vec::new(),
        inflated: 0,
    };

    // What the given commits' trees hold, read once.
    let mut known = HashSet::new();
    let mut heights = HashMap::new();
    let mut walk = clone.revwalk().map_err(unreadable)?;
    for oid in given {
        let (_, kind) = chosen.odb.read_header(*oid).map_err(unreadable)?;
        if kind != ObjectType::Commit {
            continue;
        }
        let commit = clone.find_commit(*oid).map_err(unreadable)?;
        check_height(clone, commit.tree_id(), &mut heights, bounds.object_bytes)?;
        walk_tree(
            clone,
            commit.tree_id(),
            &HashSet::new(),
            &mut known,
            &mut |_| Ok(()),
        )?;
        walk.hide(*oid).map_err(unreadable)?;
    }

    let mut seen = HashSet::new();
    let mut commits = false;
    for (_, oid) in tips {
        let (_, kind) = chosen.odb.read_header(*oid).map_err(unreadable)?;
        if kind == ObjectType::Commit {
            walk.push(*oid).map_err(unreadable)?;
            commits = true;
        } else if seen.insert(*oid) {
            chosen.add(*oid)?;
        }
    }
    if commits {
        for commit in walk {
            let commit = clone
                .find_commit(commit.map_err(unreadable)?)
                .map_err(unreadable)?;
            if seen.insert(commit.id()) {
                chosen.add(commit.id())?;
            }
            check_height(clone, commit.tree_id(), &mut heights, bounds.object_bytes)?;
            walk_tree(clone, commit.tree_id(), &known, &mut seen, &mut |oid| {
                chosen.add(oid)
            })?;
        }
    }
    Ok(chosen.objects)
}

/// Passes bytes on, hashes them and counts them, refusing past `limit`.
struct Tee<'a, W> {
    out: &'a mut W,
    hash: Sha1,
    written: u64,
    limit: u64,
    over: bool,
}

impl<W: Write> Write for Tee<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.written.saturating_add(bytes.len() as u64) > self.limit {
            self.over = true;
            return Err(io::Error::other("the pack is over its limit"));
        }
        self.out.write_all(bytes)?;
        self.hash.update(bytes);
        self.written += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// The pack type of an object's kind.
fn pack_type(kind: ObjectType) -> Option<u8> {
    match kind {
        ObjectType::Commit => Some(1),
        ObjectType::Tree => Some(2),
        ObjectType::Blob => Some(3),
        ObjectType::Tag => Some(4),
        _ => None,
    }
}

/// Writes a version 2 pack of `objects` to `out`: each object whole,
/// deflated, and the SHA-1 of what came before as the trailer. More than
/// `limit` bytes is [`WorkerFault::PackTooLarge`].
pub fn write_pack<W: Write>(
    clone: &Repository,
    objects: &[Oid],
    out: &mut W,
    limit: u64,
) -> Result<(), PackError> {
    let count =
        u32::try_from(objects.len()).map_err(|_| PackError::Fault(WorkerFault::TooManyObjects))?;
    let odb = clone
        .odb()
        .map_err(|_| PackError::Fault(WorkerFault::Unreadable))?;
    let mut tee = Tee {
        out,
        hash: Sha1::new(),
        written: 0,
        limit,
        over: false,
    };
    let result = write_entries(&odb, objects, count, &mut tee);
    match result {
        Ok(()) => Ok(()),
        Err(_) if tee.over => Err(PackError::Fault(WorkerFault::PackTooLarge)),
        Err(error) => Err(error),
    }
}

/// The header, the entries and the trailer through `tee`.
fn write_entries<W: Write>(
    odb: &git2::Odb<'_>,
    objects: &[Oid],
    count: u32,
    tee: &mut Tee<'_, W>,
) -> Result<(), PackError> {
    tee.write_all(b"PACK").map_err(PackError::Io)?;
    tee.write_all(&2_u32.to_be_bytes()).map_err(PackError::Io)?;
    tee.write_all(&count.to_be_bytes()).map_err(PackError::Io)?;
    for oid in objects {
        let object = odb
            .read(*oid)
            .map_err(|_| PackError::Fault(WorkerFault::Unreadable))?;
        let kind = pack_type(object.kind()).ok_or(PackError::Fault(WorkerFault::Unreadable))?;
        let data = object.data();
        let mut size = data.len() as u64;
        let mut first = (kind << 4) | (size & 0x0f) as u8;
        size >>= 4;
        let mut header = Vec::with_capacity(ENTRY_HEADER);
        while size > 0 {
            header.push(first | 0x80);
            first = (size & 0x7f) as u8;
            size >>= 7;
        }
        header.push(first);
        tee.write_all(&header).map_err(PackError::Io)?;
        let mut encoder = ZlibEncoder::new(&mut *tee, Compression::default());
        encoder.write_all(data).map_err(PackError::Io)?;
        encoder.finish().map_err(PackError::Io)?;
    }
    let trailer = tee.hash.clone().finalize();
    // The trailer counts toward the limit but not toward the hash.
    if tee.written.saturating_add(TRAILER) > tee.limit {
        tee.over = true;
        return Err(PackError::Fault(WorkerFault::PackTooLarge));
    }
    tee.out
        .write_all(trailer.as_slice())
        .map_err(PackError::Io)?;
    tee.written += TRAILER;
    Ok(())
}

/// A source of the pack's bytes for the scan, past the header, holding one
/// buffer and counting what remains of the entries' region.
struct Input<'a, R> {
    reader: &'a mut R,
    buffer: Vec<u8>,
    at: usize,
    filled: usize,
    remaining: u64,
}

impl<R: Read> Input<'_, R> {
    /// The next byte, or `PackMalformed` when the entries' region has ended.
    fn byte(&mut self) -> Result<u8, ExchangeRefusal> {
        if self.at == self.filled {
            self.refill()?;
        }
        let byte = self.buffer[self.at];
        self.at += 1;
        Ok(byte)
    }

    /// Fills the buffer again, which is empty. A reader that ends, fails or
    /// has nothing more before the entries' region ends is a short pack.
    fn refill(&mut self) -> Result<(), ExchangeRefusal> {
        let wanted = self
            .buffer
            .len()
            .min(usize::try_from(self.remaining).unwrap_or(usize::MAX));
        if wanted == 0 {
            return Err(ExchangeRefusal::PackMalformed);
        }
        loop {
            match self.reader.read(&mut self.buffer[..wanted]) {
                Ok(0) => return Err(ExchangeRefusal::PackMalformed),
                Ok(read) => {
                    self.at = 0;
                    self.filled = read;
                    self.remaining -= read as u64;
                    return Ok(());
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return Err(ExchangeRefusal::PackMalformed),
            }
        }
    }
}

/// Scans every entry of a pack, whose 12 header bytes are `header` and whose
/// `reader` is at byte 12 of a file `length` bytes long, before libgit2
/// indexes it.
///
/// A type of 6 or 7 is [`ExchangeRefusal::PackDelta`]; another type that is
/// not a commit, tree, blob or tag, a size header over 10 bytes, a zlib
/// stream that is short, overlong or fails, and a pack whose entries do not
/// end exactly 20 bytes before its end are `PackMalformed`; a declared size
/// over `object_bytes` is `ObjectTooLarge` and a running total over
/// `inflated_bytes` is `InflatedTooLarge`. The checksum is not read: libgit2
/// answers for it. It holds one input buffer and one output buffer.
///
/// A failing read is answered as a short pack; a caller that must tell the
/// reader's own failures apart keeps them in the reader it passes.
pub fn scan_pack<R: Read>(
    reader: &mut R,
    length: u64,
    header: &[u8; HEADER],
    bounds: &ExchangeBounds,
) -> Result<(), ExchangeRefusal> {
    let count = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    let region = length
        .checked_sub((HEADER as u64) + TRAILER)
        .ok_or(ExchangeRefusal::PackMalformed)?;
    let mut input = Input {
        reader,
        buffer: vec![0; BUFFER],
        at: 0,
        filled: 0,
        remaining: region,
    };
    let mut output = vec![0_u8; BUFFER];
    let mut inflated = 0_u64;
    for _ in 0..count {
        let first = input.byte()?;
        match (first >> 4) & 0x07 {
            1..=4 => {}
            6 | 7 => return Err(ExchangeRefusal::PackDelta),
            _ => return Err(ExchangeRefusal::PackMalformed),
        }
        let mut size = u128::from(first & 0x0f);
        let mut shift = 4;
        let mut more = first & 0x80 != 0;
        let mut read = 1;
        while more {
            if read == ENTRY_HEADER {
                return Err(ExchangeRefusal::PackMalformed);
            }
            let byte = input.byte()?;
            read += 1;
            size |= u128::from(byte & 0x7f) << shift;
            shift += 7;
            more = byte & 0x80 != 0;
        }
        if size > u128::from(bounds.object_bytes) {
            return Err(ExchangeRefusal::ObjectTooLarge);
        }
        let size = size as u64;
        inflated = inflated.saturating_add(size);
        if inflated > bounds.inflated_bytes {
            return Err(ExchangeRefusal::InflatedTooLarge);
        }
        inflate(&mut input, &mut output, size)?;
    }
    if input.at != input.filled || input.remaining != 0 {
        return Err(ExchangeRefusal::PackMalformed);
    }
    Ok(())
}

/// Inflates one zlib stream from `input` into `output`, over and over,
/// discarding what comes out, and answers whether it is exactly `size` bytes
/// long and ends.
fn inflate<R: Read>(
    input: &mut Input<'_, R>,
    output: &mut [u8],
    size: u64,
) -> Result<(), ExchangeRefusal> {
    let mut stream = Decompress::new(true);
    loop {
        if input.at == input.filled && input.remaining > 0 {
            input.refill()?;
        }
        let (in_before, out_before) = (stream.total_in(), stream.total_out());
        let status = stream
            .decompress(
                &input.buffer[input.at..input.filled],
                output,
                FlushDecompress::None,
            )
            .map_err(|_| ExchangeRefusal::PackMalformed)?;
        input.at += (stream.total_in() - in_before) as usize;
        if stream.total_out() > size {
            return Err(ExchangeRefusal::PackMalformed);
        }
        match status {
            Status::StreamEnd => {
                return if stream.total_out() == size {
                    Ok(())
                } else {
                    Err(ExchangeRefusal::PackMalformed)
                };
            }
            // Nothing consumed and nothing produced, with room in the output,
            // is a stream that cannot go on: short, when no input is left.
            Status::BufError
                if stream.total_in() == in_before && stream.total_out() == out_before =>
            {
                return Err(ExchangeRefusal::PackMalformed);
            }
            Status::Ok | Status::BufError => {}
        }
    }
}

/// What `.git` must not hold at these places relative to it: files that
/// change the history Git sees (`shallow`, grafts, alternates, commit
/// graphs) or make the folder another clone's (`commondir`, `gitdir`). The
/// two of them under `.git/worktrees/<name>/` are the worktree's own and are
/// not matched, because only whole relative paths are.
const REFUSED_PATHS: [&str; 7] = [
    "shallow",
    "info/grafts",
    "objects/info/alternates",
    "objects/info/commit-graph",
    "objects/info/commit-graphs",
    "commondir",
    "gitdir",
];

/// The longest `.git/config` (or `config.worktree`) that is scanned for
/// `include` keys; a longer one is refused.
const CONFIG_BYTES: u64 = 4 * 1024 * 1024;

/// Walks the clone's `.git` with `lstat`, following no link and holding no
/// folder open between steps, before libgit2 reads any of it (K-5; F-15 9: a
/// FIFO where Git reads a file hangs it). Any entry that is not a regular file
/// or a folder, any of [`REFUSED_PATHS`], a file outside `objects/` longer than the pack
/// bound, more entries than the object count bound, and an `include` or `includeIf`
/// section of `.git/config` or `.git/config.worktree` (read without blocking
/// after the walk, and refused when longer than the scan reads) is the
/// worker's fault.
pub fn check_clone(clone_root: &Path, bounds: &ExchangeBounds) -> Result<(), WorkerFault> {
    let git = clone_root.join(".git");
    for path in [clone_root, git.as_path()] {
        let metadata = fs::symlink_metadata(path).map_err(unreadable)?;
        if !metadata.file_type().is_dir() {
            return Err(WorkerFault::UnsafeClone);
        }
    }
    let limit = usize::try_from(bounds.pack_objects).unwrap_or(usize::MAX);
    let mut entries = 0usize;
    let mut pending: Vec<(PathBuf, PathBuf)> = vec![(git.clone(), PathBuf::new())];
    while let Some((folder, relative)) = pending.pop() {
        for entry in fs::read_dir(&folder).map_err(unreadable)? {
            let entry = entry.map_err(unreadable)?;
            entries += 1;
            if entries > limit {
                return Err(WorkerFault::TooManyObjects);
            }
            let relative = relative.join(entry.file_name());
            if REFUSED_PATHS
                .iter()
                .any(|refused| relative == Path::new(refused))
            {
                return Err(WorkerFault::UnsafeClone);
            }
            // A directory entry's metadata is of the entry itself, not of
            // what a link names.
            let metadata = entry.metadata().map_err(unreadable)?;
            let kind = metadata.file_type();
            if kind.is_dir() {
                pending.push((entry.path(), relative));
            } else if kind.is_file() {
                // `objects/` holds the dispatcher's own pack of the whole
                // history, which may be longer than the bound; libgit2 reads
                // packs without the hang a configuration file can cause.
                if !relative.starts_with("objects") && metadata.len() > bounds.pack_bytes {
                    return Err(WorkerFault::PackTooLarge);
                }
            } else {
                return Err(WorkerFault::UnsafeClone);
            }
        }
    }
    // `config`, and `config.worktree`, which libgit2 loads as well when
    // `extensions.worktreeConfig` is set.
    check_configuration(&git.join("config"), true)?;
    check_configuration(&git.join("config.worktree"), false)
}

/// Reads the configuration file `path` without blocking and refuses it when
/// it is longer than [`CONFIG_BYTES`] (libgit2 would read all of it, and the
/// scan only part) or includes another file. An absent file is fine unless
/// `required`.
fn check_configuration(path: &Path, required: bool) -> Result<(), WorkerFault> {
    let file = match open_without_blocking(path) {
        Ok(file) => file,
        Err(error) if !required && error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(unreadable(error)),
    };
    let mut text = Vec::new();
    file.take(CONFIG_BYTES + 1)
        .read_to_end(&mut text)
        .map_err(unreadable)?;
    if text.len() as u64 > CONFIG_BYTES || includes_another_file(&text) {
        return Err(WorkerFault::UnsafeClone);
    }
    Ok(())
}

/// Opens `path` for reading, refusing a link and not waiting on a FIFO that
/// replaced it after the walk.
fn open_without_blocking(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    options.open(path)
}

/// Whether configuration text has a section that includes another file: a
/// `[` followed, past any white space and in any case, by `include` (which
/// also matches `includeIf`). Over-matching only makes more of the worker's
/// own doing its fault.
fn includes_another_file(text: &[u8]) -> bool {
    let lower: Vec<u8> = text.iter().map(u8::to_ascii_lowercase).collect();
    let mut from = 0;
    while let Some(found) = lower[from..].iter().position(|byte| *byte == b'[') {
        let mut next = from + found + 1;
        while lower.get(next).is_some_and(u8::is_ascii_whitespace) {
            next += 1;
        }
        if lower[next..].starts_with(b"include") {
            return true;
        }
        from += found + 1;
    }
    false
}
