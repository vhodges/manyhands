//! The approval check's file-by-file merge (K-19, decision 2).
//!
//! [`merge_snapshots`] merges two snapshots over their base, path by path. It
//! uses [`merge_paths`], the per-path decision behind the guard's E, and adds
//! libgit2's text merge where both sides changed a regular file. It reads no
//! attribute, runs no merge driver and detects no rename, so the operator's
//! Git setup cannot change its answer, and it writes nothing: a merged file's
//! blob ID is computed by hashing it.

use git2::{ObjectType, Oid};

use super::history::{HistoryProblem, Merged, Reader, Snapshot, Version, merge_paths, unreadable};

/// The most a file may hold for the merge to read it (R-24): a larger file
/// changed on both sides is a conflict.
const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Why two snapshots do not merge.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MergeProblem {
    /// The first path, in byte order, the merge cannot decide.
    Conflict(Vec<u8>),
    /// The history cannot be read, or is beyond a bound.
    History(HistoryProblem),
}

impl From<HistoryProblem> for MergeProblem {
    fn from(problem: HistoryProblem) -> MergeProblem {
        MergeProblem::History(problem)
    }
}

/// Whether `mode` is a regular file's, executable or not.
pub(super) fn is_regular(mode: u32) -> bool {
    matches!(mode, 0o100644 | 0o100755)
}

/// The merge of `ours` and `theirs` over `base`, path by path.
///
/// The decision for a path is [`merge_paths`]'s: the side that differs from
/// the base, either when they agree, and a conflict for a path both changed
/// and for a file against a folder (that path and every path below it,
/// whatever the base holds). Where both sides changed a regular file and the
/// modes resolve (they are equal, or one side keeps the base's, which takes
/// the other's), the content is decided by blob IDs first and, when both
/// differ from the base and each other, by [`file_merge`] of the three blobs,
/// each at most 16 MiB; a clean result is hashed as a blob, in the resolved
/// mode. Anything else that both sides changed is a conflict.
pub(crate) fn merge_snapshots(
    reader: &Reader<'_>,
    base: &Snapshot,
    ours: &Snapshot,
    theirs: &Snapshot,
) -> Result<Snapshot, MergeProblem> {
    let mut merged = Snapshot::default();
    for (path, outcome) in merge_paths(base, ours, theirs) {
        let version = match outcome {
            Merged::Version(version) => version,
            Merged::Absent => continue,
            Merged::Conflict => {
                let both =
                    both_changed(reader, base.get(&path), ours.get(&path), theirs.get(&path))?;
                match both {
                    Some(version) => version,
                    None => return Err(MergeProblem::Conflict(path)),
                }
            }
        };
        merged.paths.insert(path, version);
    }
    Ok(merged)
}

/// What a path that [`merge_paths`] calls a conflict becomes when all three
/// versions are regular files, their modes resolve and their contents merge
/// cleanly; `None` when it stays a conflict. A file against a folder never
/// gets here with three versions: a clash leaves the path absent on one side.
fn both_changed(
    reader: &Reader<'_>,
    base: Option<Version>,
    ours: Option<Version>,
    theirs: Option<Version>,
) -> Result<Option<Version>, HistoryProblem> {
    let (Some(base), Some(ours), Some(theirs)) = (base, ours, theirs) else {
        return Ok(None);
    };
    if ![base, ours, theirs]
        .iter()
        .all(|version| is_regular(version.mode))
    {
        return Ok(None);
    }
    let Some(mode) = resolved_mode(base.mode, ours.mode, theirs.mode) else {
        return Ok(None);
    };
    let id = if ours.id == base.id {
        theirs.id
    } else if theirs.id == base.id || theirs.id == ours.id {
        ours.id
    } else {
        for version in [base, ours, theirs] {
            if reader.header(version.id)?.0 > MAX_FILE_BYTES {
                return Ok(None);
            }
        }
        let content = file_merge(
            &reader.blob(base.id, MAX_FILE_BYTES, false)?,
            &reader.blob(ours.id, MAX_FILE_BYTES, false)?,
            &reader.blob(theirs.id, MAX_FILE_BYTES, false)?,
        )?;
        let Some(content) = content else {
            return Ok(None);
        };
        Oid::hash_object(ObjectType::Blob, &content).map_err(unreadable)?
    };
    Ok(Some(Version { id, mode }))
}

/// The mode a merge gives: the same on both sides, or the side that changed
/// it when the other keeps the base's; `None` when neither holds.
fn resolved_mode(base: u32, ours: u32, theirs: u32) -> Option<u32> {
    if ours == theirs || theirs == base {
        Some(ours)
    } else if ours == base {
        Some(theirs)
    } else {
        None
    }
}

/// libgit2's three-way text merge of `ours` and `theirs` over `base`, with
/// its default options: `Some` of the merged content when it is clean, `None`
/// when it is not (a conflict, or binary input: a NUL byte in any of the
/// three). It reads no attribute and runs no merge driver, and it needs no
/// repository.
///
/// This is the Cycle's one `unsafe` block. `git2`'s `merge_file_from_index`
/// reaches the same merge through index entries, and its `MergeFileResult`
/// builds a slice from libgit2's pointer without a null check, which libgit2
/// leaves null for an empty merged result (F-18); this calls
/// `git_merge_file` directly and checks it.
pub(crate) fn file_merge(
    base: &[u8],
    ours: &[u8],
    theirs: &[u8],
) -> Result<Option<Vec<u8>>, HistoryProblem> {
    // libgit2 allocates through an allocator that `git_libgit2_init` sets and
    // refuses every allocation before it; a test of this function may be the
    // process's first libgit2 call (F-25).
    libgit2_sys::init();
    // SAFETY:
    // - `git_merge_file_input` and `git_merge_file_result` are `repr(C)`
    //   structs of integers and raw pointers, for which all-zero bytes are a
    //   valid value; each input is then set up by `git_merge_file_input_init`
    //   at the struct's current version, which `ptr` and `size` complete.
    // - Each input's `ptr` and `size` come from a live slice that outlives the
    //   call, so the pointer is valid for `size` bytes (for an empty slice it
    //   is dangling, and libgit2 does not read through a pointer whose size is
    //   zero). libgit2 only reads the inputs: it takes `*const` and copies
    //   what it keeps. Their `path` stays null and their `mode` zero, which
    //   libgit2 defaults.
    // - `result` is a valid, zeroed out parameter that libgit2 fills, and the
    //   options pointer is null, which means the defaults.
    // - On an error, libgit2 has released anything it allocated into `result`
    //   itself, so `result` is not used or freed again (a second
    //   `git_merge_file_result_free` would free it twice).
    // - On success `result.ptr` is either null (libgit2 leaves it null for an
    //   empty merged result, and for one that is not automergeable) or points
    //   at `result.len` bytes libgit2 allocated and owns until
    //   `git_merge_file_result_free`. A slice is built from it only when it
    //   is not null and the result is clean, and is copied out before the
    //   free; the result is freed once, on every path that reaches it.
    unsafe {
        let mut inputs: [libgit2_sys::git_merge_file_input; 3] = std::mem::zeroed();
        for (input, bytes) in inputs.iter_mut().zip([base, ours, theirs]) {
            if libgit2_sys::git_merge_file_input_init(input, 1) < 0 {
                return Err(unreadable("libgit2 could not set up a file to merge"));
            }
            input.ptr = bytes.as_ptr().cast();
            input.size = bytes.len();
        }
        let mut result: libgit2_sys::git_merge_file_result = std::mem::zeroed();
        let code = libgit2_sys::git_merge_file(
            &mut result,
            &inputs[0],
            &inputs[1],
            &inputs[2],
            std::ptr::null(),
        );
        if code < 0 {
            return Err(unreadable("libgit2 failed to merge a file"));
        }
        let outcome = if result.automergeable == 0 {
            Ok(None)
        } else if result.ptr.is_null() {
            if result.len == 0 {
                Ok(Some(Vec::new()))
            } else {
                Err(unreadable("libgit2 gave merged content without a pointer"))
            }
        } else {
            Ok(Some(
                std::slice::from_raw_parts(result.ptr.cast::<u8>(), result.len).to_vec(),
            ))
        };
        libgit2_sys::git_merge_file_result_free(&mut result);
        outcome
    }
}
