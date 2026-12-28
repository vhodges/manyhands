//! The exchange (K-7): the packs and ref lists that pass between the
//! dispatcher and a worker.
//!
//! For each run the dispatcher writes `exchange/<worker>/in/pack`, a pack of
//! every object the given refs reach, and `in/refs`, one line `<id> <ref>` for
//! each. The worker's side writes `out/pack` and `out/refs`: a pack and one
//! line `<id> <ref>` per branch of its clone. The dispatcher reads what the
//! worker returns defensively, whoever wrote it ([`read_returned`]), indexes
//! the pack into its clone ([`index_returned`]) and writes each listed ref
//! under `refs/manyhands-factory/runs/<run>/`, where it stays until
//! [`delete_run_refs`] takes it away. The worker's names never become a branch
//! of the clone.
//!
//! The exchange compiles on every platform. Opening a file without following
//! a link or blocking, and the folders' modes, need Unix: elsewhere a file is
//! refused as [`ExchangeRefusal::NotRegular`] and the folders as
//! [`ExchangeError::Unsupported`] (R-28).

use std::{
    collections::{BTreeMap, HashSet},
    fmt,
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use git2::{Oid, Reference, Repository};

use super::pack::scan_pack;

/// The ref a returned branch is kept under until its run is over.
const RUN_REFS: &str = "refs/manyhands-factory/runs/";

/// Where the files of one worker's runs are. The worker's name may hold
/// spaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerFolders {
    /// `exchange/<worker>/in`: the pack and refs the dispatcher gives.
    pub input: PathBuf,
    /// `exchange/<worker>/out`: the pack and refs the worker returns.
    pub output: PathBuf,
    /// `workers/<worker>`: where the worker's clone lives while it runs.
    pub work: PathBuf,
}

/// The bounds on what a worker returns. Production's are the default;
/// tests inject small ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExchangeBounds {
    /// The largest ref list, in bytes.
    pub ref_bytes: u64,
    /// The most lines in a ref list.
    pub ref_lines: usize,
    /// The largest pack, in bytes.
    pub pack_bytes: u64,
    /// The most objects a pack's header may count.
    pub pack_objects: u32,
    /// The most bytes one object may inflate to.
    pub object_bytes: u64,
    /// The most bytes all of a pack's objects may inflate to together.
    pub inflated_bytes: u64,
}

impl Default for ExchangeBounds {
    /// 1 MiB and 10,000 lines; 1 GiB and 1,000,000 objects; 512 MiB an
    /// object and 4 GiB in all, inflated.
    fn default() -> Self {
        Self {
            ref_bytes: 1024 * 1024,
            ref_lines: 10_000,
            pack_bytes: 1024 * 1024 * 1024,
            pack_objects: 1_000_000,
            object_bytes: 512 * 1024 * 1024,
            inflated_bytes: 4 * 1024 * 1024 * 1024,
        }
    }
}

/// What a worker returned, read and checked but not yet indexed. It keeps the
/// pack's file open and the 12 header bytes that were checked: indexing feeds
/// libgit2 those bytes and then the rest of the file, so the object count
/// libgit2 sizes its tables from is the one that was bounded, even if the file
/// changes after the check. That a body changed after the scan is not caught
/// (a delta body would pass libgit2's own checks) is safe because no worker
/// process remains when the dispatcher reads (R-4): nothing can change it.
#[derive(Debug)]
pub struct Returned {
    /// The listed branches in the order the worker gave them: the full name
    /// under `refs/heads/` and its object ID.
    pub refs: Vec<(String, Oid)>,
    /// The object count the pack's header gives.
    pub objects: u32,
    pack: File,
    pack_path: PathBuf,
    pack_length: u64,
    header: [u8; 12],
}

/// Why what a worker returned was refused (R-21): a closed list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExchangeRefusal {
    /// A file is not there.
    Missing,
    /// A file is a link, a FIFO, a folder or anything else but a regular file.
    NotRegular,
    /// A file or a line count is over its bound.
    TooLarge,
    /// The ref list has a line that is not `<id> <name>`, a name listed twice
    /// or a name that is a folder of another.
    RefsMalformed,
    /// The pack has no header of a version 2 pack.
    PackMalformed,
    /// The pack's header counts more objects than the bound.
    TooManyObjects,
    /// libgit2 refused to index the pack.
    PackRefused,
    /// A listed ref names an object the clone does not hold.
    ObjectMissing,
    /// The pack has an entry that is a delta.
    PackDelta,
    /// The pack has an object whose declared size is over the bound.
    ObjectTooLarge,
    /// The pack's objects inflate to more than the bound together.
    InflatedTooLarge,
}

impl ExchangeRefusal {
    /// The refusal's code, in snake case.
    pub fn code(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::NotRegular => "not_regular",
            Self::TooLarge => "too_large",
            Self::RefsMalformed => "refs_malformed",
            Self::PackMalformed => "pack_malformed",
            Self::TooManyObjects => "too_many_objects",
            Self::PackRefused => "pack_refused",
            Self::ObjectMissing => "object_missing",
            Self::PackDelta => "pack_delta",
            Self::ObjectTooLarge => "object_too_large",
            Self::InflatedTooLarge => "inflated_too_large",
        }
    }
}

impl fmt::Display for ExchangeRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for ExchangeRefusal {}

/// Why reading or indexing what a worker returned did not finish.
#[derive(Debug)]
pub enum ExchangeFailure {
    /// What the worker's files are is refused: the run is flagged (R-21).
    Refused(ExchangeRefusal),
    /// The dispatcher's own environment failed (an I/O error on its side, a
    /// stale lock on a quarantine ref): not the worker's fault, so the run
    /// waits and the operator is told, and nothing is flagged.
    Local(ExchangeError),
}

impl fmt::Display for ExchangeFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(refusal) => refusal.fmt(formatter),
            Self::Local(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ExchangeFailure {}

impl From<ExchangeRefusal> for ExchangeFailure {
    fn from(refusal: ExchangeRefusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<ExchangeError> for ExchangeFailure {
    fn from(error: ExchangeError) -> Self {
        Self::Local(error)
    }
}

/// Why the dispatcher could not prepare its own side of the exchange.
#[derive(Debug)]
pub enum ExchangeError {
    /// This platform cannot open files or make folders as the exchange needs.
    Unsupported,
    /// The worker's name is not one a folder can be named after.
    InvalidWorker,
    /// A folder is a symbolic link.
    Link(PathBuf),
    /// A path that must be a folder is something else.
    NotDirectory(PathBuf),
    /// A folder's group or others can access it.
    NotPrivate(PathBuf),
    /// Reading, making or writing a path failed.
    Io(PathBuf, io::ErrorKind),
    /// Git failed, with this code.
    Git(git2::ErrorCode),
}

impl fmt::Display for ExchangeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => formatter.write_str("the exchange needs Unix"),
            Self::InvalidWorker => formatter.write_str("the worker's name is not valid"),
            Self::Link(path) => write!(formatter, "{} is a symbolic link", path.display()),
            Self::NotDirectory(path) => write!(formatter, "{} is not a folder", path.display()),
            Self::NotPrivate(path) => write!(
                formatter,
                "{} can be accessed by its group or others",
                path.display()
            ),
            Self::Io(path, kind) => write!(formatter, "{}: {kind}", path.display()),
            Self::Git(code) => write!(formatter, "git failed: {code:?}"),
        }
    }
}

impl std::error::Error for ExchangeError {}

impl From<git2::Error> for ExchangeError {
    fn from(error: git2::Error) -> Self {
        Self::Git(error.code())
    }
}

/// Makes `exchange/`, `workers/`, `exchange/<worker>/`, `in`, `out` and
/// `workers/<worker>/` under `directory` with mode 0700 when they are absent,
/// refuses a link, a file or a folder its group or others can access, and
/// empties `in` and `out` (R-7).
#[cfg(unix)]
pub fn prepare_folders(directory: &Path, worker: &str) -> Result<WorkerFolders, ExchangeError> {
    if !super::valid_worker_name(worker) {
        return Err(ExchangeError::InvalidWorker);
    }
    let exchange = directory.join("exchange");
    let exchange_worker = exchange.join(worker);
    let workers = directory.join("workers");
    let folders = WorkerFolders {
        input: exchange_worker.join("in"),
        output: exchange_worker.join("out"),
        work: workers.join(worker),
    };
    for path in [
        &exchange,
        &exchange_worker,
        &folders.input,
        &folders.output,
        &workers,
        &folders.work,
    ] {
        private_folder(path)?;
    }
    empty_folder(&folders.input)?;
    empty_folder(&folders.output)?;
    Ok(folders)
}

/// The exchange's folders need Unix.
#[cfg(not(unix))]
pub fn prepare_folders(_directory: &Path, _worker: &str) -> Result<WorkerFolders, ExchangeError> {
    Err(ExchangeError::Unsupported)
}

/// Makes `path` with mode 0700 when it is absent; otherwise it must be a
/// folder and not a link, and neither its group nor others may access it.
#[cfg(unix)]
fn private_folder(path: &Path) -> Result<(), ExchangeError> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let io_error = |error: io::Error| ExchangeError::Io(path.to_owned(), error.kind());
    // A second look covers a folder that appears between the first and the
    // making of it.
    for _ in 0..2 {
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(ExchangeError::Link(path.to_owned()));
            }
            Ok(metadata) if !metadata.file_type().is_dir() => {
                return Err(ExchangeError::NotDirectory(path.to_owned()));
            }
            Ok(metadata) if metadata.permissions().mode() & 0o077 != 0 => {
                return Err(ExchangeError::NotPrivate(path.to_owned()));
            }
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                match std::fs::DirBuilder::new().mode(0o700).create(path) {
                    Ok(()) => {
                        // The process's umask may have cleared owner bits.
                        return std::fs::set_permissions(
                            path,
                            std::fs::Permissions::from_mode(0o700),
                        )
                        .map_err(io_error);
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(io_error(error)),
                }
            }
            Err(error) => return Err(io_error(error)),
        }
    }
    Err(ExchangeError::Io(
        path.to_owned(),
        io::ErrorKind::AlreadyExists,
    ))
}

/// Removes everything in the folder `path`, links as links.
#[cfg(unix)]
fn empty_folder(path: &Path) -> Result<(), ExchangeError> {
    let io_error = |error: io::Error| ExchangeError::Io(path.to_owned(), error.kind());
    for entry in std::fs::read_dir(path).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let is_folder = entry.file_type().map_err(io_error)?.is_dir();
        if is_folder {
            std::fs::remove_dir_all(entry.path()).map_err(io_error)?;
        } else {
            std::fs::remove_file(entry.path()).map_err(io_error)?;
        }
    }
    Ok(())
}

/// Writes `in/pack`, every object the given refs reach, streamed from the
/// packbuilder, and `in/refs`, one line `<id> <ref>` for each given ref in
/// name order (R-8).
pub fn write_pack_in(
    clone: &Repository,
    given: &BTreeMap<String, Oid>,
    folders: &WorkerFolders,
) -> Result<(), ExchangeError> {
    let mut walk = clone.revwalk()?;
    for oid in given.values() {
        walk.push(*oid)?;
    }
    let mut builder = clone.packbuilder()?;
    builder.insert_walk(&mut walk)?;

    let pack_path = folders.input.join("pack");
    let mut pack = create_new(&pack_path)?;
    let mut failure = None;
    let built = builder.foreach(|chunk| match pack.write_all(chunk) {
        Ok(()) => true,
        Err(error) => {
            failure = Some(error);
            false
        }
    });
    if let Some(error) = failure {
        return Err(ExchangeError::Io(pack_path, error.kind()));
    }
    built?;
    pack.flush()
        .map_err(|error| ExchangeError::Io(pack_path, error.kind()))?;

    let refs_path = folders.input.join("refs");
    let list: String = given
        .iter()
        .map(|(name, oid)| format!("{oid} {name}\n"))
        .collect();
    create_new(&refs_path).and_then(|mut refs| {
        refs.write_all(list.as_bytes())
            .map_err(|error| ExchangeError::Io(refs_path.clone(), error.kind()))
    })
}

/// A new file at `path`, which must not exist.
fn create_new(path: &Path) -> Result<File, ExchangeError> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| ExchangeError::Io(path.to_owned(), error.kind()))
}

/// Opens `out/refs` and `out/pack` without following a link or blocking,
/// checks that each is a regular file, reads the ref list and the pack's
/// header, scans every entry of the pack ([`scan_pack`]: no delta, no size
/// over a bound, every stream whole) and leaves the file at byte 12, and
/// refuses what the bounds or K-7 forbid. Nothing is indexed. What
/// the worker's files are is [`ExchangeFailure::Refused`]; an I/O error on the
/// dispatcher's side is [`ExchangeFailure::Local`].
pub fn read_returned(
    folders: &WorkerFolders,
    bounds: ExchangeBounds,
) -> Result<Returned, ExchangeFailure> {
    let refs = read_refs(&folders.output.join("refs"), bounds)?;

    let pack_path = folders.output.join("pack");
    let (pack, pack_length) = open_regular(&pack_path)?;
    if pack_length > bounds.pack_bytes {
        return Err(ExchangeRefusal::TooLarge.into());
    }
    let mut header = [0_u8; 12];
    if pack_length < 12 {
        return Err(ExchangeRefusal::PackMalformed.into());
    }
    match (&pack).read_exact(&mut header) {
        Ok(()) => {}
        // The file shrank after it was measured.
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            return Err(ExchangeRefusal::PackMalformed.into());
        }
        Err(error) => return Err(local_io(&pack_path, &error)),
    }
    let version = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
    if &header[..4] != b"PACK" || version != 2 {
        return Err(ExchangeRefusal::PackMalformed.into());
    }
    let objects = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);
    if objects > bounds.pack_objects {
        return Err(ExchangeRefusal::TooManyObjects.into());
    }
    // Every entry is read before libgit2 sees the file: no delta, no size over
    // a bound, every stream whole.
    let mut watched = Watched {
        file: &pack,
        failed: false,
    };
    let scanned = scan_pack(&mut watched, pack_length, &header, &bounds);
    if watched.failed {
        return Err(local_io(&pack_path, &io::Error::other("a read failed")));
    }
    scanned?;
    (&pack)
        .seek(SeekFrom::Start(12))
        .map_err(|error| local_io(&pack_path, &error))?;
    Ok(Returned {
        refs,
        objects,
        pack,
        pack_path,
        pack_length,
        header,
    })
}

/// A pack file that notes when a read of it fails, so that the dispatcher's
/// own I/O error is told apart from a pack the scan refuses.
struct Watched<'a> {
    file: &'a File,
    failed: bool,
}

impl Read for Watched<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read(buffer);
        if matches!(&read, Err(error) if error.kind() != io::ErrorKind::Interrupted) {
            self.failed = true;
        }
        read
    }
}

/// An I/O error on the dispatcher's side at `path`.
fn local_io(path: &Path, error: &io::Error) -> ExchangeFailure {
    ExchangeFailure::Local(ExchangeError::Io(path.to_owned(), error.kind()))
}

/// Opens `path` for reading without following a link or blocking, and gives
/// the file and its length when `fstat` says it is a regular file.
#[cfg(unix)]
fn open_regular(path: &Path) -> Result<(File, u64), ExchangeFailure> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|error| match (error.kind(), error.raw_os_error()) {
            (io::ErrorKind::NotFound | io::ErrorKind::NotADirectory, _) => {
                ExchangeFailure::Refused(ExchangeRefusal::Missing)
            }
            // What the worker made a path: a link (`O_NOFOLLOW`), a file it
            // closed to us, a device. Anything else (`EMFILE`, `EIO`) is ours.
            (
                _,
                Some(
                    libc::ELOOP
                    | libc::EACCES
                    | libc::EPERM
                    | libc::ENXIO
                    | libc::EISDIR
                    | libc::ENODEV,
                ),
            ) => ExchangeFailure::Refused(ExchangeRefusal::NotRegular),
            _ => local_io(path, &error),
        })?;
    let metadata = file.metadata().map_err(|error| local_io(path, &error))?;
    if !metadata.file_type().is_file() {
        return Err(ExchangeRefusal::NotRegular.into());
    }
    Ok((file, metadata.len()))
}

/// Without Unix a file cannot be opened as the exchange needs.
#[cfg(not(unix))]
fn open_regular(_path: &Path) -> Result<(File, u64), ExchangeFailure> {
    Err(ExchangeRefusal::NotRegular.into())
}

/// Reads and parses a ref list.
fn read_refs(path: &Path, bounds: ExchangeBounds) -> Result<Vec<(String, Oid)>, ExchangeFailure> {
    let (file, length) = open_regular(path)?;
    if length > bounds.ref_bytes {
        return Err(ExchangeRefusal::TooLarge.into());
    }
    // The file may have grown since it was measured.
    let mut bytes = Vec::new();
    file.take(bounds.ref_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| local_io(path, &error))?;
    if bytes.len() as u64 > bounds.ref_bytes {
        return Err(ExchangeRefusal::TooLarge.into());
    }
    Ok(parse_refs(&bytes, bounds)?)
}

fn parse_refs(bytes: &[u8], bounds: ExchangeBounds) -> Result<Vec<(String, Oid)>, ExchangeRefusal> {
    let text = std::str::from_utf8(bytes).map_err(|_| ExchangeRefusal::RefsMalformed)?;
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let lines: Vec<&str> = text
        .strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect();
    if lines.len() > bounds.ref_lines {
        return Err(ExchangeRefusal::TooLarge);
    }
    let refs = lines
        .into_iter()
        .map(|line| parse_line(line).ok_or(ExchangeRefusal::RefsMalformed))
        .collect::<Result<Vec<_>, _>>()?;
    let mut names = HashSet::new();
    for (name, _) in &refs {
        if !names.insert(name.as_str()) {
            return Err(ExchangeRefusal::RefsMalformed);
        }
    }
    for (name, _) in &refs {
        let inside_another = name
            .match_indices('/')
            .any(|(index, _)| names.contains(&name[..index]));
        if inside_another {
            return Err(ExchangeRefusal::RefsMalformed);
        }
    }
    Ok(refs)
}

/// One line: 40 lower-case hex digits, one space and a name under
/// `refs/heads/` that Git accepts.
fn parse_line(line: &str) -> Option<(String, Oid)> {
    let (id, name) = line.split_once(' ')?;
    let hex = id.len() == 40
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    let branch = name.strip_prefix("refs/heads/")?;
    if !hex || branch.is_empty() || name.contains('\0') || !Reference::is_valid_name(name) {
        return None;
    }
    Some((name.to_owned(), Oid::from_str(id).ok()?))
}

/// Streams the pack through the clone's `Odb::packwriter` (R-9), checks that
/// every listed object is in the clone and writes each listed ref under
/// `refs/manyhands-factory/runs/<run>/`, keeping one already there at the same
/// ID, so that reading the same files again writes the same refs. Returns the
/// list as the worker gave it. The writer is fed the header [`read_returned`]
/// checked and then the file from byte 12, so the count libgit2 sees is the
/// bounded one. A pack libgit2 refuses as a pack, and a listed object the clone
/// does not hold, is [`ExchangeFailure::Refused`]; a failure of the
/// dispatcher's own environment (the disk, a descriptor, a stale lock on a
/// quarantine ref) is [`ExchangeFailure::Local`]. Nothing is written when an
/// object is missing.
pub fn index_returned(
    clone: &Repository,
    returned: &Returned,
    run: i64,
) -> Result<Vec<(String, Oid)>, ExchangeFailure> {
    let odb = clone.odb().map_err(local_git)?;
    {
        let mut writer = odb.packwriter().map_err(local_git)?;
        // A refused write has libgit2's own error behind it, and says whose
        // fault it was.
        let written = |error: io::Error| match error.kind() {
            io::ErrorKind::Other => indexer_failure(&git2::Error::last_error(-1)),
            _ => local_io(&returned.pack_path, &error),
        };
        writer.write_all(&returned.header).map_err(written)?;
        let mut pack = &returned.pack;
        pack.seek(SeekFrom::Start(12))
            .map_err(|error| local_io(&returned.pack_path, &error))?;
        // A pack that has grown since it was measured is cut where it was;
        // one that has shrunk fails libgit2's checks.
        let mut remaining = returned.pack_length.saturating_sub(12);
        let mut buffer = vec![0_u8; 64 * 1024];
        while remaining > 0 {
            let wanted = buffer
                .len()
                .min(usize::try_from(remaining).unwrap_or(usize::MAX));
            match pack.read(&mut buffer[..wanted]) {
                Ok(0) => break,
                Ok(read) => {
                    writer.write_all(&buffer[..read]).map_err(written)?;
                    remaining -= read as u64;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(local_io(&returned.pack_path, &error)),
            }
        }
        writer.commit().map_err(|error| indexer_failure(&error))?;
    }
    for (_, oid) in &returned.refs {
        if !odb.exists(*oid) {
            return Err(ExchangeRefusal::ObjectMissing.into());
        }
    }
    for (name, oid) in &returned.refs {
        let quarantined = format!("{RUN_REFS}{run}/{name}");
        if clone.refname_to_id(&quarantined).ok() == Some(*oid) {
            continue;
        }
        clone
            .reference(&quarantined, *oid, true, "manyhands factory: returned")
            .map_err(local_git)?;
    }
    Ok(returned.refs.clone())
}

/// A Git failure that is not about the pack's content.
fn local_git(error: git2::Error) -> ExchangeFailure {
    ExchangeFailure::Local(ExchangeError::from(error))
}

/// What a failure of the indexer says: the system's (a full disk, no
/// descriptors, no memory) is the dispatcher's, anything else is the pack's.
fn indexer_failure(error: &git2::Error) -> ExchangeFailure {
    use git2::ErrorClass;
    match error.class() {
        ErrorClass::Os | ErrorClass::NoMemory | ErrorClass::Filesystem | ErrorClass::Thread => {
            ExchangeFailure::Local(ExchangeError::Git(error.code()))
        }
        _ => ExchangeRefusal::PackRefused.into(),
    }
}

/// Deletes every ref under `refs/manyhands-factory/runs/<run>/`.
pub fn delete_run_refs(clone: &Repository, run: i64) -> Result<(), ExchangeError> {
    let prefix = format!("{RUN_REFS}{run}/");
    let mut names = Vec::new();
    for reference in clone.references()? {
        if let Some(name) = reference?.name().filter(|name| name.starts_with(&prefix)) {
            names.push(name.to_owned());
        }
    }
    for name in names {
        clone.find_reference(&name)?.delete()?;
    }
    Ok(())
}
