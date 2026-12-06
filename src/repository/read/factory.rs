//! Every registration's definition set, read at a tip (design Part B).

use std::path::{Path, PathBuf};

use git2::{ErrorCode, Oid, Repository};

use super::{ReadError, RepositorySummaryDto};
use crate::{
    canonical::{self, Integration, RepositoryConfig},
    factory::{DefinitionSet, RegisteredSet, RepositoryUrl, read_definition_set},
    repository::{RepositoryService, remote::RemoteRefPlan, setup::record::SetupKind},
    results::ResultCode,
};

/// Which tip of a registration's primary branch is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionTip {
    /// The local primary, `refs/heads/<primary>`.
    Local,
    /// The published primary, the tracking ref `refs/remotes/<remote>/<primary>`.
    Published,
}

impl RepositoryService {
    /// Every registration's URL, mode and definition set at `tip`, in the
    /// order `list_repositories` gives (by root).
    ///
    /// The tip is named by the configuration committed at the registration's
    /// local primary; for `Published`, the configuration at the published tip
    /// then gives the URL and the mode. A registration with no published tip
    /// has no set under `Published`. A registration with a pending enable
    /// setup (no configuration yet) has no set; one with a pending change
    /// setup keeps its set. A root that is gone, a configuration at the tip
    /// that is missing or invalid, or a Git error gives `Err(code)` for that
    /// registration only.
    pub fn definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError> {
        let listed = self.list_repositories()?;
        Ok(listed
            .items
            .iter()
            .map(|registration| registered_set(registration, tip))
            .collect())
    }
}

/// What one registration's tip holds.
struct TipRead {
    url: Option<RepositoryUrl>,
    pull_request: bool,
    tip_exists: bool,
    set: Option<DefinitionSet>,
}

fn registered_set(registration: &RepositorySummaryDto, tip: DefinitionTip) -> RegisteredSet {
    let root = PathBuf::from(&registration.root);
    let pending_enable = registration
        .setup
        .as_ref()
        .is_some_and(|setup| setup.kind == SetupKind::Enable.as_str());
    if pending_enable {
        return RegisteredSet {
            root,
            url: None,
            pull_request: false,
            tip_exists: false,
            has_configuration: false,
            set: Ok(None),
        };
    }
    match read_tip(
        &root,
        registration.configuration.primary_branch.as_deref(),
        tip,
    ) {
        Ok(read) => RegisteredSet {
            root,
            url: read.url,
            pull_request: read.pull_request,
            tip_exists: read.tip_exists,
            has_configuration: true,
            set: Ok(read.set),
        },
        Err(code) => RegisteredSet {
            root,
            url: None,
            pull_request: false,
            tip_exists: false,
            has_configuration: true,
            set: Err(code),
        },
    }
}

fn read_tip(root: &Path, primary: Option<&str>, tip: DefinitionTip) -> Result<TipRead, ResultCode> {
    let repository = Repository::open(root).map_err(|_| ResultCode::RepositoryInaccessible)?;
    // The index has no primary for a registration whose configuration it
    // has seen missing or invalid.
    let primary = primary.ok_or(ResultCode::InvalidConfiguration)?;
    let local = commit_at(&repository, &format!("refs/heads/{primary}"))?
        .ok_or(ResultCode::InvalidConfiguration)?;
    let local_configuration = configuration_at(&repository, local)?;
    // The index's primary must be the one the configuration committed there
    // names.
    if local_configuration.primary_branch != primary {
        return Err(ResultCode::InvalidConfiguration);
    }
    // The URL is the fetch URL of the remote the local primary's
    // configuration names, for either tip; the tip's configuration gives only
    // the mode.
    let url = remote_url(&repository, &local_configuration);
    let (commit, configuration) = match tip {
        DefinitionTip::Local => (local, local_configuration),
        DefinitionTip::Published => {
            let published = match &local_configuration.publication_remote {
                None => None,
                Some(remote) => {
                    let plan = RemoteRefPlan::from_configuration(
                        remote,
                        &local_configuration.primary_branch,
                    )
                    .map_err(|_| ResultCode::InvalidConfiguration)?;
                    commit_at(&repository, plan.primary().tracking_ref())?
                }
            };
            match published {
                Some(commit) => (commit, configuration_at(&repository, commit)?),
                // Nothing published: no tip and no set, and the local
                // configuration's mode is the best known.
                None => {
                    return Ok(TipRead {
                        url,
                        pull_request: local_configuration.integration() == Integration::PullRequest,
                        tip_exists: false,
                        set: None,
                    });
                }
            }
        }
    };
    let set = read_definition_set(&repository, commit).map_err(|_| ResultCode::InternalError)?;
    Ok(TipRead {
        url,
        pull_request: configuration.integration() == Integration::PullRequest,
        tip_exists: true,
        set,
    })
}

/// The commit `name` points at, or `None` when there is no such ref.
fn commit_at(repository: &Repository, name: &str) -> Result<Option<Oid>, ResultCode> {
    match repository
        .find_reference(name)
        .and_then(|reference| reference.peel_to_commit())
    {
        Ok(commit) => Ok(Some(commit.id())),
        Err(error) if error.code() == ErrorCode::NotFound => Ok(None),
        Err(_) => Err(ResultCode::InternalError),
    }
}

/// The configuration committed at `commit`; missing or invalid is
/// `invalid_configuration`.
fn configuration_at(repository: &Repository, commit: Oid) -> Result<RepositoryConfig, ResultCode> {
    let tree = repository
        .find_commit(commit)
        .and_then(|commit| commit.tree())
        .map_err(|_| ResultCode::InternalError)?;
    let entry = match tree.get_path(Path::new(canonical::CONFIG_PATH)) {
        Ok(entry) => entry,
        Err(error) if error.code() == ErrorCode::NotFound => {
            return Err(ResultCode::InvalidConfiguration);
        }
        Err(_) => return Err(ResultCode::InternalError),
    };
    let blob = repository
        .find_blob(entry.id())
        .map_err(|_| ResultCode::InvalidConfiguration)?;
    std::str::from_utf8(blob.content())
        .ok()
        .and_then(|text| canonical::parse_repository_config(text).ok())
        .ok_or(ResultCode::InvalidConfiguration)
}

/// The publication remote's fetch URL in the clone, normalised. No remote
/// named, a remote the clone lacks or a URL that does not parse gives none.
fn remote_url(repository: &Repository, configuration: &RepositoryConfig) -> Option<RepositoryUrl> {
    let remote = repository
        .find_remote(configuration.publication_remote.as_deref()?)
        .ok()?;
    RepositoryUrl::parse(remote.url()?)
}

#[cfg(test)]
mod tests;
