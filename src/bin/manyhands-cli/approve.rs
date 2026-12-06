//! `factory approve [--digest <d>]` (Wave 07 Cycle 04, K-14, design Part F):
//! the definition files waiting for the owner's approval in the factory's own
//! data directory, each with its diff, and the approval of the ones with a
//! digest.
//!
//! The CLI opens a second service over `<factory directory>/data`, whatever
//! `MANYHANDS_DATA_DIR` says, when its registry is there; it creates nothing
//! when it is not. It is catalogued as a read, as `request cancel` is, and
//! keeps no request record.

use std::{collections::BTreeSet, path::Path};

use clap::ArgMatches;
use manyhands::{
    factory::{
        ApprovalEntry, ApprovedBy, DefinitionDigest, FactoryStore, FactoryStoreError,
        RegisteredSet, RepositoryUrl, UnreadReason, WaitingChange, WaitingFile, waiting,
    },
    repository::{DefinitionTip, ReadError, RepositoryService},
    results::{Envelope, ResultCode, Scope},
};
use serde::Serialize;
use time::OffsetDateTime;

use crate::{
    human,
    mutate::Session,
    render::{Output, envelope_output, failure_output},
};

/// One waiting `(source, path, digest)` with the registrations whose sets
/// hold it and the bytes an approval would store.
struct Entry {
    file: WaitingFile,
    content: Option<Vec<u8>>,
    roots: Vec<String>,
}

struct Unread {
    root: String,
    reason: UnreadReason,
    code: Option<ResultCode>,
}

struct Listing {
    waiting: Vec<Entry>,
    unread: Vec<Unread>,
}

/// What a run answers: the entries still waiting, the ones it approved and
/// what could not be read, under the code of the answer.
pub struct Report {
    code: ResultCode,
    waiting: Vec<Entry>,
    approved: Vec<Entry>,
    unread: Vec<Unread>,
}

/// The listing of `sets` against `store`: for each registration with a URL
/// and a published tip, `waiting` over its set's files (none when it has no
/// set, so that its approved files are listed as removals), one entry for
/// each `(source, path, digest)` with every registration that holds it.
/// A registration whose published tip does not exist, or that could not be
/// read, is `unread` and offers no removal (ruling 3-6).
fn listing(
    sets: &[RegisteredSet],
    store: Option<&FactoryStore>,
) -> Result<Listing, FactoryStoreError> {
    let mut found: Vec<Entry> = Vec::new();
    let mut unread = Vec::new();
    // The files each source's readable registrations hold at their published
    // tips, even one with no bytes: a registration that lacks the workflow
    // does not remove what another clone of the same URL still holds
    // (ruling 10-1).
    let mut held: BTreeSet<(&RepositoryUrl, &str)> = BTreeSet::new();
    for registered in sets {
        if let (Ok(set), true, Some(url), true) = (
            &registered.set,
            registered.has_configuration,
            &registered.url,
            registered.tip_exists,
        ) {
            for file in set.iter().flat_map(|set| &set.files) {
                held.insert((url, file.path.as_str()));
            }
        }
    }
    for registered in sets {
        let root = registered.root.to_string_lossy().into_owned();
        let mut skip = |reason, code| {
            unread.push(Unread {
                root: root.clone(),
                reason,
                code,
            });
        };
        let set = match &registered.set {
            Err(code) => {
                skip(UnreadReason::Unreadable, Some(*code));
                continue;
            }
            Ok(set) => set,
        };
        if !registered.has_configuration {
            skip(UnreadReason::SetupPending, None);
            continue;
        }
        let Some(url) = &registered.url else {
            skip(UnreadReason::NoUrl, None);
            continue;
        };
        if !registered.tip_exists {
            skip(UnreadReason::NoPublishedPrimary, None);
            continue;
        }
        let files = set.as_ref().map_or(&[][..], |set| &set.files[..]);
        for file in waiting(store, url, files)? {
            if file.change == WaitingChange::Removed && held.contains(&(url, file.path.as_str())) {
                continue;
            }
            if let Some(entry) = found.iter_mut().find(|entry| {
                entry.file.source == file.source
                    && entry.file.path == file.path
                    && entry.file.digest == file.digest
            }) {
                if !entry.roots.contains(&root) {
                    entry.roots.push(root.clone());
                }
                continue;
            }
            let content = match file.change {
                WaitingChange::Removed => None,
                _ => files
                    .iter()
                    .find(|candidate| candidate.path == file.path)
                    .and_then(|candidate| candidate.bytes.clone()),
            };
            found.push(Entry {
                file,
                content,
                roots: vec![root.clone()],
            });
        }
    }
    Ok(Listing {
        waiting: found,
        unread,
    })
}

fn store_error(error: FactoryStoreError) -> ReadError {
    match error {
        // A row changed between the listing and the approval: nothing was
        // approved.
        FactoryStoreError::Conflict { .. } => ReadError::new(ResultCode::ExternalChange),
        _ => ReadError::new(ResultCode::InternalError),
    }
}

/// The listing, or the approval of `digest`, over `sets` and the store in
/// `directory` (`None`: no factory directory, so no store).
///
/// With a digest, every entry with it is approved in one transaction of the
/// store, each only if its row still is the one the listing was made
/// against; a row changed meanwhile is `external_change` and approves
/// nothing. No entry with the digest, but a stored row holding it (an
/// approval, or an approved removal's token) is `already_applied`; neither is
/// `invalid_input`. `between` runs after the listing and before the
/// approval.
fn run(
    sets: &[RegisteredSet],
    directory: Option<&Path>,
    digest: Option<DefinitionDigest>,
    now: OffsetDateTime,
    between: impl FnOnce(),
) -> Result<Report, ReadError> {
    let store = match directory {
        Some(directory) => FactoryStore::open_existing(directory).map_err(store_error)?,
        None => None,
    };
    let Listing { waiting, unread } = listing(sets, store.as_ref()).map_err(store_error)?;
    let Some(digest) = digest else {
        return Ok(Report {
            code: ResultCode::Ok,
            waiting,
            approved: Vec::new(),
            unread,
        });
    };
    let (matched, waiting): (Vec<Entry>, Vec<Entry>) = waiting
        .into_iter()
        .partition(|entry| entry.file.digest == digest);
    if matched.is_empty() {
        let held = match &store {
            Some(store) => store.holds_digest(&digest).map_err(store_error)?,
            None => false,
        };
        return if held {
            Ok(Report {
                code: ResultCode::AlreadyApplied,
                waiting,
                approved: Vec::new(),
                unread,
            })
        } else {
            Err(ReadError::new(ResultCode::InvalidInput))
        };
    }
    between();
    let directory = directory.ok_or_else(|| ReadError::new(ResultCode::PathNotFound))?;
    let store = FactoryStore::open_or_create(directory).map_err(store_error)?;
    let mut approvals = Vec::with_capacity(matched.len());
    for entry in &matched {
        let file = &entry.file;
        approvals.push(
            match (file.change, file.approved.as_ref(), &entry.content) {
                (WaitingChange::Removed, Some(approved), _) => ApprovalEntry::removal(
                    &file.source,
                    &file.path,
                    approved,
                    ApprovedBy::Approve,
                    now,
                ),
                (_, _, Some(content)) => ApprovalEntry::file(
                    &file.source,
                    &file.path,
                    content,
                    file.digest,
                    file.prior,
                    ApprovedBy::Approve,
                    now,
                ),
                _ => return Err(ReadError::new(ResultCode::InternalError)),
            },
        );
    }
    store.approve_all(&approvals).map_err(store_error)?;
    Ok(Report {
        code: ResultCode::Ok,
        waiting,
        approved: matched,
        unread,
    })
}

/// The factory directory as the answer names it.
#[derive(Debug, Serialize)]
pub struct FactoryDirectoryDto {
    /// Null when no directory could be determined (no home directory and no
    /// `MANYHANDS_FACTORY_DIR`).
    pub path: Option<String>,
    pub exists: bool,
}

#[derive(Debug, Serialize)]
pub struct WaitingFileDto {
    pub source: String,
    pub path: String,
    pub digest: String,
    pub approved_digest: Option<String>,
    pub change: &'static str,
    pub diff: String,
    pub roots: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct UnreadDto {
    pub root: String,
    pub reason: &'static str,
    pub code: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct FactoryApproveDto {
    pub factory_directory: FactoryDirectoryDto,
    pub waiting: Vec<WaitingFileDto>,
    pub unread: Vec<UnreadDto>,
    pub approved: Vec<WaitingFileDto>,
}

fn entry_dto(entry: &Entry) -> WaitingFileDto {
    WaitingFileDto {
        source: entry.file.source.as_str().to_owned(),
        path: entry.file.path.clone(),
        digest: entry.file.digest.to_hex(),
        approved_digest: entry.file.approved.map(|digest| digest.to_hex()),
        change: entry.file.change.as_str(),
        diff: entry.file.diff.clone(),
        roots: entry.roots.clone(),
    }
}

fn data(directory: Option<&Path>, exists: bool, report: &Report) -> FactoryApproveDto {
    FactoryApproveDto {
        factory_directory: FactoryDirectoryDto {
            path: directory.map(|path| path.to_string_lossy().into_owned()),
            exists,
        },
        waiting: report.waiting.iter().map(entry_dto).collect(),
        unread: report
            .unread
            .iter()
            .map(|unread| UnreadDto {
                root: unread.root.clone(),
                reason: unread.reason.as_str(),
                code: unread.code.map(ResultCode::as_str),
            })
            .collect(),
        approved: report.approved.iter().map(entry_dto).collect(),
    }
}

/// What `--digest` and the factory directory must be before anything is
/// read: a digest of 64 lowercase hexadecimal characters (`invalid_input`),
/// and, with one, a directory that is there (`path_not_found`). Gives the
/// digest and whether the directory exists.
fn precheck(
    directory: Option<&Path>,
    digest: Option<&str>,
) -> Result<(Option<DefinitionDigest>, bool), ReadError> {
    let digest = digest
        .map(|text| {
            DefinitionDigest::from_hex(text).ok_or_else(|| ReadError::new(ResultCode::InvalidInput))
        })
        .transpose()?;
    let exists = directory.is_some_and(Path::is_dir);
    if digest.is_some() && !exists {
        return Err(ReadError::new(ResultCode::PathNotFound));
    }
    Ok((digest, exists))
}

/// The answer to `factory approve` over `sets`: the listing, or the approval
/// of `digest`.
fn answer(
    sets: &[RegisteredSet],
    directory: Option<&Path>,
    exists: bool,
    digest: Option<DefinitionDigest>,
    now: OffsetDateTime,
    between: impl FnOnce(),
) -> Result<Envelope<FactoryApproveDto>, ReadError> {
    let report = run(sets, directory.filter(|_| exists), digest, now, between)?;
    Ok(Envelope::read_answer(
        "factory approve",
        Scope::default(),
        report.code,
        data(directory, exists, &report),
    ))
}

/// `factory approve`: the registrations of the factory's own data directory,
/// read at their published tips, or none when it has no registry.
pub fn factory_approve(
    service: &RepositoryService,
    session: &Session,
    args: &ArgMatches,
) -> Output {
    let compute = || -> Result<Envelope<FactoryApproveDto>, ReadError> {
        let directory = service.factory_directory();
        let digest = args.get_one::<String>("digest").map(String::as_str);
        // Before anything is opened: a malformed digest and a missing
        // directory are answered without reading a registry.
        let (digest, exists) = precheck(directory, digest)?;
        let sets = match directory
            .filter(|_| exists)
            .map(|directory| directory.join("data"))
            .filter(|data| data.join("manyhands.sqlite3").is_file())
        {
            Some(data) => RepositoryService::open_at(&data)
                .map_err(ReadError::from)?
                .definition_sets(DefinitionTip::Published)?,
            None => Vec::new(),
        };
        answer(
            &sets,
            directory,
            exists,
            digest,
            OffsetDateTime::now_utc(),
            || {},
        )
    };
    match compute() {
        Ok(envelope) => {
            let code = envelope.code;
            envelope_output(session.json, &envelope, |data| {
                human::factory_approve(data, code)
            })
        }
        Err(error) => failure_output(session.json, &error.to_envelope("factory approve"), None),
    }
}

#[cfg(test)]
#[path = "approve_tests.rs"]
mod tests;
