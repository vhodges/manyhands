//! Which definition set governs each registered repository.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use super::{
    DefinitionDigest, DefinitionProblem, DefinitionProblemCode, DefinitionSet, RepositoryUrl,
    WORKFLOW_PATH,
};
use crate::results::ResultCode;

/// One registration's URL, mode and set, at the tip read.
///
/// `set` is `Ok(None)` for a registration with no set at that tip (a pending
/// enable setup is one), and `Err(code)` when the registration could not be
/// read. A set exists only when the tip holds a definition file (the
/// workflow or an agent): `Ok(Some(set))` with no file in it is no set.
/// `tip_exists` says whether the tip itself existed, so a registration with
/// no published primary is told apart from one whose tip holds no factory
/// directory. `has_configuration` is false for a registration with a pending
/// enable setup, which has none: it is no hub and cannot be served, and the
/// rule that a registration without a URL is unreadable does not reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisteredSet {
    pub root: PathBuf,
    pub url: Option<RepositoryUrl>,
    pub pull_request: bool,
    pub tip_exists: bool,
    pub has_configuration: bool,
    pub set: Result<Option<DefinitionSet>, ResultCode>,
}

/// For each source URL whose approved `workflow.toml` is in the store (a
/// removal is not one), the `serves` of that workflow. A URL with agent
/// approvals alone is not in it and is no source. The store fills it;
/// governance reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApprovedCoverage {
    sources: BTreeMap<RepositoryUrl, Vec<RepositoryUrl>>,
}

impl ApprovedCoverage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the `serves` of `source`'s approved workflow. Recording a
    /// source again replaces its `serves`.
    pub fn insert(&mut self, source: RepositoryUrl, serves: Vec<RepositoryUrl>) {
        self.sources.insert(source, serves);
    }

    /// Whether `source` has an approved workflow.
    pub fn has_workflow(&self, source: &RepositoryUrl) -> bool {
        self.sources.contains_key(source)
    }

    /// The approved `serves` of `source`, empty when it has none.
    pub fn serves(&self, source: &RepositoryUrl) -> &[RepositoryUrl] {
        self.sources.get(source).map_or(&[], Vec::as_slice)
    }
}

/// What governs a registration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GovernanceState {
    /// No set covers it.
    None,
    /// One source covers it.
    Governed,
    /// Two or more sources cover it.
    Conflict,
    /// Its own set could not be read.
    Unreadable,
}

impl GovernanceState {
    pub const ALL: [Self; 4] = [Self::None, Self::Governed, Self::Conflict, Self::Unreadable];

    /// The published snake-case text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Governed => "governed",
            Self::Conflict => "conflict",
            Self::Unreadable => "unreadable",
        }
    }
}

/// One registration's governance. `sources` names each covering source by
/// its first root in byte order; `code` is the failure of an unreadable
/// registration; `complete` is false for every registration while any is
/// unreadable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryGovernance {
    pub root: PathBuf,
    pub state: GovernanceState,
    pub sources: Vec<PathBuf>,
    pub code: Option<ResultCode>,
    pub complete: bool,
}

/// A source and the registrations it holds: `name` is its first root in byte
/// order, the one `RepositoryGovernance::sources` names it by, and `members`
/// are every root whose set (or approved coverage) it is, in the order the
/// registrations were given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GovernanceSource {
    pub name: PathBuf,
    pub members: Vec<PathBuf>,
}

/// The governance of every registration of one data directory, in the order
/// given. `unreadable` lists the unreadable roots; `problems` hold the
/// `unmatched_url` problems of the workflows read, each with the root that
/// names its source; `sources` lists the sources by name, in byte order, with
/// their members, so a read can tell which source a registration belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Governance {
    pub repositories: Vec<RepositoryGovernance>,
    pub unreadable: Vec<PathBuf>,
    pub problems: Vec<(PathBuf, DefinitionProblem)>,
    pub sources: Vec<GovernanceSource>,
}

/// The repository a registration belongs to: registrations with one URL are
/// one repository; one without a URL is a repository of its own.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Repository {
    Url(RepositoryUrl),
    Alone(usize),
}

/// One or more registrations whose set (or, with approvals, whose approved
/// coverage) governs.
struct Source<'a> {
    /// Indices into the registrations, in the order given.
    members: Vec<usize>,
    /// The first member's set; `None` where the source holds only approvals.
    set: Option<&'a DefinitionSet>,
}

/// Two registrations of one URL with these files are one source.
type MergeKey = (RepositoryUrl, Vec<(String, DefinitionDigest)>);

/// Decides which source governs each registration (design Part B).
///
/// Where `approved` is given, a source also covers by the approved `serves`
/// of its URL, so a pulled change can add coverage but not remove it; without
/// it, only the tips count and a source in pull-request mode serves no other
/// repository.
pub fn governance(sets: &[RegisteredSet], approved: Option<&ApprovedCoverage>) -> Governance {
    let repository = |index: usize| match &sets[index].url {
        Some(url) => Repository::Url(url.clone()),
        None => Repository::Alone(index),
    };

    // Where approvals are read, a registration with no URL cannot be
    // matched against them: it is unreadable (decision 9).
    let unreadable_code = |registered: &RegisteredSet| match &registered.set {
        Err(code) => Some(*code),
        Ok(_) if approved.is_some() && registered.has_configuration && registered.url.is_none() => {
            Some(ResultCode::PublicationRemoteRequired)
        }
        Ok(_) => None,
    };

    // Step 2: sources, and which registrations merge into one. A set exists
    // only when the tip holds a definition file.
    let mut sources: Vec<Source<'_>> = Vec::new();
    let mut merged: HashMap<MergeKey, usize> = HashMap::new();
    // The first source of each URL that has a set.
    let mut first_with_set: HashMap<&RepositoryUrl, usize> = HashMap::new();
    let mut approval_only: Vec<(usize, &RepositoryUrl)> = Vec::new();
    for (index, registered) in sets.iter().enumerate() {
        if unreadable_code(registered).is_some() {
            continue;
        }
        let set = match &registered.set {
            Ok(Some(set)) if !set.files.is_empty() => set,
            _ => {
                // No set: a source only by the approved workflow of its URL.
                if let (Some(approved), Some(url)) = (approved, &registered.url)
                    && approved.has_workflow(url)
                {
                    approval_only.push((index, url));
                }
                continue;
            }
        };
        // A file that was not read has no digest to compare: it never merges.
        let key = registered.url.as_ref().and_then(|url| {
            let files = set
                .files
                .iter()
                .map(|file| Some((file.path.clone(), file.digest?)))
                .collect::<Option<Vec<_>>>()?;
            Some((url.clone(), files))
        });
        let source = match key.as_ref().and_then(|key| merged.get(key)) {
            Some(&source) => {
                sources[source].members.push(index);
                source
            }
            None => {
                if let Some(key) = key {
                    merged.insert(key, sources.len());
                }
                sources.push(Source {
                    members: vec![index],
                    set: Some(set),
                });
                sources.len() - 1
            }
        };
        if let Some(url) = &registered.url {
            first_with_set.entry(url).or_insert(source);
        }
    }
    // A registration with approvals and no set joins its URL's source when
    // another registration of the URL has a set; otherwise those of a URL
    // are one source that covers by the approved `serves`.
    for (index, url) in approval_only {
        let source = match first_with_set.get(url) {
            Some(&source) => source,
            None => *merged.entry((url.clone(), Vec::new())).or_insert_with(|| {
                sources.push(Source {
                    members: Vec::new(),
                    set: None,
                });
                sources.len() - 1
            }),
        };
        sources[source].members.push(index);
    }
    // A source is named by its first root in byte order.
    let named = |source: &Source<'_>| -> PathBuf {
        source
            .members
            .iter()
            .map(|&member| &sets[member].root)
            .min_by(|a, b| bytes(a).cmp(bytes(b)))
            .cloned()
            .unwrap_or_default()
    };
    let mut sources: Vec<(PathBuf, Source<'_>)> = sources
        .into_iter()
        .map(|source| (named(&source), source))
        .collect();
    sources.sort_by(|(a, _), (b, _)| bytes(a).cmp(bytes(b)));

    // Step 3: coverage. Step 6: a `serves` URL no registration has.
    let registered_urls: BTreeSet<&RepositoryUrl> = sets
        .iter()
        .filter_map(|registered| registered.url.as_ref())
        .collect();
    let mut problems = Vec::new();
    let coverage: Vec<BTreeSet<Repository>> = sources
        .iter()
        .map(|(name, source)| {
            let mut covered = BTreeSet::from([repository(source.members[0])]);
            let direct = source
                .members
                .iter()
                .all(|&member| !sets[member].pull_request);
            if let Some(set) = source.set {
                for (index, url) in tip_serves(set) {
                    if !registered_urls.contains(&url) {
                        problems.push((
                            name.clone(),
                            DefinitionProblem {
                                path: WORKFLOW_PATH.to_owned(),
                                code: DefinitionProblemCode::UnmatchedUrl,
                                key: Some(format!("serves[{index}]")),
                            },
                        ));
                    }
                    if direct {
                        covered.insert(Repository::Url(url));
                    }
                }
            }
            if let (Some(approved), Some(url)) = (approved, &sets[source.members[0]].url) {
                covered.extend(approved.serves(url).iter().cloned().map(Repository::Url));
            }
            covered
        })
        .collect();

    // Steps 4 and 5: the state of each registration, and completeness.
    let unreadable: Vec<PathBuf> = sets
        .iter()
        .filter(|registered| unreadable_code(registered).is_some())
        .map(|registered| registered.root.clone())
        .collect();
    let repositories = sets
        .iter()
        .enumerate()
        .map(|(index, registered)| {
            let (state, covering, code) = match unreadable_code(registered) {
                Some(code) => (GovernanceState::Unreadable, Vec::new(), Some(code)),
                None => {
                    let wanted = repository(index);
                    let covering: Vec<PathBuf> = sources
                        .iter()
                        .zip(&coverage)
                        .filter(|(_, covered)| covered.contains(&wanted))
                        .map(|((name, _), _)| name.clone())
                        .collect();
                    let state = match covering.len() {
                        0 => GovernanceState::None,
                        1 => GovernanceState::Governed,
                        _ => GovernanceState::Conflict,
                    };
                    (state, covering, None)
                }
            };
            RepositoryGovernance {
                root: registered.root.clone(),
                state,
                sources: covering,
                code,
                complete: unreadable.is_empty(),
            }
        })
        .collect();
    let sources = sources
        .iter()
        .map(|(name, source)| GovernanceSource {
            name: name.clone(),
            members: source
                .members
                .iter()
                .map(|&member| sets[member].root.clone())
                .collect(),
        })
        .collect();
    Governance {
        repositories,
        unreadable,
        problems,
        sources,
    }
}

fn bytes(path: &std::path::Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// The `serves` URLs of the tip's workflow, each with its index in the list
/// as written, when the workflow parses. A workflow that is TOML but not
/// valid (R-15) still gives the URLs of its `serves` that normalise; one that
/// is not TOML, or was not read, gives none.
fn tip_serves(set: &DefinitionSet) -> Vec<(usize, RepositoryUrl)> {
    match &set.workflow {
        Some(Ok(workflow)) => workflow
            .serves
            .iter()
            .enumerate()
            .filter_map(|(index, text)| Some((index, RepositoryUrl::parse(text)?)))
            .collect(),
        Some(Err(_)) => {
            let Some(text) = set
                .files
                .iter()
                .find(|file| file.path == WORKFLOW_PATH)
                .and_then(|file| file.bytes.as_deref())
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
            else {
                return Vec::new();
            };
            let Ok(table) = text.parse::<toml::Table>() else {
                return Vec::new();
            };
            let Some(toml::Value::Array(items)) = table.get("serves") else {
                return Vec::new();
            };
            items
                .iter()
                .enumerate()
                .filter_map(|(index, item)| Some((index, RepositoryUrl::parse(item.as_str()?)?)))
                .collect()
        }
        None => Vec::new(),
    }
}
