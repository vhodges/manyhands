//! The approval check's file-by-file merge (K-19, decision 2).
//!
//! [`merge_snapshots`] merges two snapshots over their base, path by path. It
//! uses [`merge_paths`], the per-path decision behind the guard's E, and adds
//! libgit2's text merge where both sides changed a regular file. It reads no
//! attribute, runs no merge driver and detects no rename, so the operator's
//! Git setup cannot change its answer, and it writes nothing: a merged file's
//! blob ID is computed by hashing it.

use git2::{ObjectType, Oid};

use super::history::{
    HistoryProblem, Merged, Reader, Snapshot, Version, is_regular, merge_paths, unreadable,
};

/// The most a file may hold for the merge to read it (R-24): a larger file
/// changed on both sides is a conflict.
const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// The most lines a file may have on any side for the merge to read it
/// (Cycle 05 decision 15): libgit2's xdiff allocates for every line of each
/// side and keeps both diff environments alive, so a 16 MiB file of one-byte
/// lines would need several gigabytes. A file with more is a conflict, and
/// libgit2 never sees it; at the cap the three sides need about 300 MB.
const MAX_FILE_LINES: usize = 1_000_000;

/// The version of `git_merge_file_input` the inputs are set up at
/// (`GIT_MERGE_FILE_INPUT_VERSION` in libgit2's `merge.h`).
const MERGE_FILE_INPUT_VERSION: u32 = 1;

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

/// The merge of `ours` and `theirs` over `base`, path by path.
///
/// The decision for a path is [`merge_paths`]'s: the side that differs from
/// the base, either when they agree, and a conflict for a path both changed
/// and for a file against a folder (that path and every path below it,
/// whatever the base holds). Where both sides changed a regular file and the
/// modes resolve (they are equal, or one side keeps the base's, which takes
/// the other's), the content is decided by blob IDs first and, when both
/// differ from the base and each other, by [`file_merge`] of the three blobs,
/// each at most 16 MiB and at most 1,000,000 lines on a side (decision 15;
/// the caps are this function's, since `file_merge` itself reads whatever it
/// is given); a clean result is hashed as a blob, in the resolved mode.
/// Anything else that both sides changed is a conflict.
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
        let (base, ours, theirs) = (
            reader.blob(base.id, MAX_FILE_BYTES, false)?,
            reader.blob(ours.id, MAX_FILE_BYTES, false)?,
            reader.blob(theirs.id, MAX_FILE_BYTES, false)?,
        );
        if [&base, &ours, &theirs]
            .iter()
            .any(|content| lines(content) > MAX_FILE_LINES)
        {
            return Ok(None);
        }
        let content = file_merge(&base, &ours, &theirs)?;
        let Some(content) = content else {
            return Ok(None);
        };
        Oid::hash_object(ObjectType::Blob, &content).map_err(unreadable)?
    };
    Ok(Some(Version { id, mode }))
}

/// The lines of `content`: its `\n` bytes, and a last line without one.
fn lines(content: &[u8]) -> usize {
    let newlines = content.iter().filter(|byte| **byte == b'\n').count();
    newlines + usize::from(content.last().is_some_and(|byte| *byte != b'\n'))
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
/// when it is not (a conflict, or binary input: libgit2 reads an input as
/// binary when a NUL byte is among its first 8,000 bytes, or when it is over
/// about 1 GiB, and does not merge it). It reads no attribute and runs no
/// merge driver, and it needs no repository. It puts no cap on the size or the
/// lines of its inputs: decision 15's caps (16 MiB and 1,000,000 lines on a
/// side) are its caller's, and [`merge_snapshots`] makes a file over either a
/// conflict before it calls this.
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
    // - After an error return, `result` is not used or freed. In libgit2
    //   1.9.7 (`libgit2-sys` is pinned at `=0.18.8`) `git_merge_file` returns
    //   from a failed argument assertion before it clears `result`, so it stays
    //   our zeroed struct; `merge_file__binary` always returns 0; and
    //   `merge_file__xdiff` clears `out` first and fails (a size over
    //   `LONG_MAX`, `xdl_merge` below zero, a failed `git__strdup` of the
    //   path) before it assigns `out->ptr`, then frees `out` itself at `done:`,
    //   which frees two null pointers. So after an error `ptr` and `path` are
    //   null: not freeing leaks nothing, and a second free would be a
    //   harmless `free(NULL)`. Not freeing is the more robust choice: if a
    //   later libgit2 assigned a field before failing, its own free would
    //   leave that pointer dangling, and ours would free it twice.
    // - On success `result.ptr` is null in two cases, and only these. First,
    //   for input libgit2 reads as binary, which it does not merge
    //   (`automergeable` is 0). Second, for a clean empty result that
    //   `xdl_merge` takes from one of its one-sided branches (one side's
    //   edit script is empty, so the result is the other side, and it copies
    //   that side only when its size is not zero; `xmerge.c`, around lines
    //   711-729, in libgit2 1.9.7), where `result.len` is 0 (F-18, F-25). A
    //   clean empty result of `xdl_do_merge` is not null: its buffer is
    //   `xdl_malloc(size)` for a size of 0, which glibc answers with a
    //   non-null pointer, and a platform that answered null would make
    //   `xdl_merge` fail, which is an error return, not a success. So a
    //   clean result with a null pointer and a length is never accepted, and
    //   one with a non-null pointer and a length of 0 is a valid empty
    //   slice. An xdiff conflict is not automergeable either but returns the
    //   text with conflict markers. Otherwise `ptr` points at `result.len`
    //   bytes libgit2 allocated and owns until `git_merge_file_result_free`.
    //   A slice is built from it only when it is not null and the result is
    //   clean, and is copied out before the free; the result is freed once,
    //   on every path that returns after a success.
    unsafe {
        let mut inputs: [libgit2_sys::git_merge_file_input; 3] = std::mem::zeroed();
        for (input, bytes) in inputs.iter_mut().zip([base, ours, theirs]) {
            if libgit2_sys::git_merge_file_input_init(input, MERGE_FILE_INPUT_VERSION) < 0 {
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
