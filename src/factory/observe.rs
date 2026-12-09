//! Recording what a fetch brings: the commits seen, the comments a person
//! added to a ticket's branch and the ticket's own work (K-3, Part C).
//!
//! A recording takes the steps of the design's Part C in order. The clone
//! passes Cycle 05's repository checks first. Then every commit reachable from
//! a ref under `refs/remotes/<remote>/` that the store has not seen is
//! recorded, in transactions of at most [`BATCH`] commits, before anything
//! else is. Then each ticket whose branch moved is taken in the order of the
//! branch's name, in one transaction that holds its comments seen, its events
//! and its last seen tip, so that a recording cut short and resumed does not
//! record a ticket's events twice. The last seen tips of the other refs are
//! written last, and the tip of a ref that is gone is kept.
//!
//! A tip is written only after every commit before it is recorded: the walk
//! of the next recording hides the tips it finds, and so assumes the commits
//! behind them are in.

use std::{collections::BTreeMap, fmt, path::Path};

use git2::{ObjectType, Oid, Repository, Sort};
use rusqlite::{Transaction, TransactionBehavior, params};

use super::guard::judge;
use super::history::{
    Bounds, HistoryProblem, Reader, check_repository, is_regular, lookup, merge_base, snapshot,
};
use super::records::next_sequence;
use super::{FactoryStore, FactoryStoreError, RepositoryUrl, is_factory_address};
use crate::canonical::{CanonicalItem, ItemId, parse_item};

/// How many commits one transaction records at most.
const BATCH: usize = 10_000;

/// The raw mode of a folder entry.
const FOLDER: u32 = 0o040000;

/// What one recording wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FetchRecord {
    /// The commits recorded as seen.
    pub commits: usize,
    /// The comment events recorded.
    pub comment_events: usize,
    /// The change events recorded.
    pub change_events: usize,
}

/// Why a recording failed.
#[derive(Debug)]
pub enum ObserveError {
    /// The clone fails Cycle 05's repository checks (F-6): the problem's text.
    /// Nothing is recorded.
    Repository(String),
    /// Git could not read the clone.
    Git(git2::Error),
    /// The store could not be read or written.
    Store(FactoryStoreError),
}

impl ObserveError {
    /// Why the recording failed, in plain words: git's message without its
    /// class and code, and no database text.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Repository(problem) => format!("the clone cannot be read: {problem}"),
            Self::Git(error) => format!("git: {}", error.message()),
            Self::Store(error) => error.describe().to_owned(),
        }
    }
}

impl fmt::Display for ObserveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repository(problem) => write!(formatter, "the clone cannot be read: {problem}"),
            Self::Git(error) => write!(formatter, "git: {error}"),
            Self::Store(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ObserveError {}

impl From<git2::Error> for ObserveError {
    fn from(error: git2::Error) -> Self {
        Self::Git(error)
    }
}

impl From<FactoryStoreError> for ObserveError {
    fn from(error: FactoryStoreError) -> Self {
        Self::Store(error)
    }
}

impl From<rusqlite::Error> for ObserveError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Store(FactoryStoreError::Sqlite(error))
    }
}

/// Records what the fetch into `repository` brought, as `source`'s records:
/// the module says what and in which order. `remote` is the publication
/// remote and `primary` the published primary branch's name.
///
/// A change event's subject is the full ID of the tip that was judged.
pub fn record_fetch(
    store: &FactoryStore,
    repository: &Repository,
    source: &RepositoryUrl,
    remote: &str,
    primary: &str,
) -> Result<FetchRecord, ObserveError> {
    record_fetch_with(
        store,
        repository,
        source,
        remote,
        primary,
        BATCH,
        Bounds::DEFAULT,
    )
}

/// [`record_fetch`] with the number of commits one transaction records and
/// the bounds of each ticket's judgement.
pub(super) fn record_fetch_with(
    store: &FactoryStore,
    repository: &Repository,
    source: &RepositoryUrl,
    remote: &str,
    primary: &str,
    batch: usize,
    bounds: Bounds,
) -> Result<FetchRecord, ObserveError> {
    check_repository(repository).map_err(|problem| ObserveError::Repository(problem.describe()))?;
    let listed = list_refs(repository, remote)?;
    let previous = read_tips(store, source)?;
    let mut record = FetchRecord {
        commits: record_commits(store, repository, source, &listed, &previous, batch.max(1))?,
        ..FetchRecord::default()
    };
    let published = listed
        .get(&format!("refs/remotes/{remote}/{primary}"))
        .copied();
    let prefix = format!("refs/remotes/{remote}/manyhands/ticket/");
    for (name, tip) in &listed {
        let Some(ticket) = name.strip_prefix(&prefix).and_then(|text| {
            text.parse::<ItemId>()
                .ok()
                .filter(|id| id.to_string() == text)
        }) else {
            continue;
        };
        if previous.get(name) == Some(tip) {
            continue;
        }
        let step = Step {
            store,
            repository,
            source,
            ticket: &ticket,
            name,
            tip: *tip,
            last: previous.get(name).copied(),
            published,
            bounds,
        };
        let (comment_events, change_event) = step.record()?;
        record.comment_events += comment_events;
        record.change_events += usize::from(change_event);
    }
    write_tips(store, source, &listed)?;
    Ok(record)
}

fn begin(store: &FactoryStore) -> Result<Transaction<'_>, ObserveError> {
    Ok(Transaction::new_unchecked(
        &store.connection,
        TransactionBehavior::Immediate,
    )?)
}

/// Whether `oid` is a commit in the clone.
fn is_commit(repository: &Repository, oid: Oid) -> Result<bool, git2::Error> {
    Ok(repository.odb()?.read_header(oid)?.1 == ObjectType::Commit)
}

/// Every ref under `refs/remotes/<remote>/` that names a commit directly:
/// a symbolic ref (the remote's `HEAD`) and a ref at another object, a tag
/// included, are left out, and nothing is peeled.
fn list_refs(repository: &Repository, remote: &str) -> Result<BTreeMap<String, Oid>, ObserveError> {
    let prefix = format!("refs/remotes/{remote}/");
    let mut listed = BTreeMap::new();
    for reference in repository.references()? {
        let reference = reference?;
        let name = String::from_utf8_lossy(reference.name_bytes()).into_owned();
        if !name.starts_with(&prefix) {
            continue;
        }
        let Some(oid) = reference.target() else {
            continue;
        };
        if is_commit(repository, oid)? {
            listed.insert(name, oid);
        }
    }
    Ok(listed)
}

/// The last seen tip of each of `source`'s refs, by the ref's full name.
fn read_tips(
    store: &FactoryStore,
    source: &RepositoryUrl,
) -> Result<BTreeMap<String, Oid>, ObserveError> {
    let mut statement = store
        .connection
        .prepare("SELECT ref, oid FROM seen_tips WHERE source = ?1")?;
    let rows = statement.query_map(params![source.as_str()], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut tips = BTreeMap::new();
    for row in rows {
        let (name, oid) = row?;
        let oid = Oid::from_str(&oid)
            .ok()
            .filter(|parsed| parsed.to_string() == oid)
            .ok_or_else(|| FactoryStoreError::Corrupt(format!("the commit ID {oid:?}")))?;
        tips.insert(name, oid);
    }
    Ok(tips)
}

/// Step 2: records each commit reachable from a listed ref and not yet seen,
/// hiding every previous tip the clone still holds, and gives how many it
/// recorded. Each transaction holds `batch` commits at most.
fn record_commits(
    store: &FactoryStore,
    repository: &Repository,
    source: &RepositoryUrl,
    listed: &BTreeMap<String, Oid>,
    previous: &BTreeMap<String, Oid>,
    batch: usize,
) -> Result<usize, ObserveError> {
    let mut walk = repository.revwalk()?;
    // Parents before children, so that a place says which came first.
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::REVERSE)?;
    for tip in listed.values() {
        walk.push(*tip)?;
    }
    for old in previous.values() {
        if is_commit(repository, *old).unwrap_or(false) {
            walk.hide(*old)?;
        }
    }
    let mut recorded = 0;
    let mut held = 0;
    let mut transaction = begin(store)?;
    for oid in walk {
        let oid = oid?.to_string();
        let seen: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM seen_commits WHERE source = ?1 AND oid = ?2)",
            params![source.as_str(), oid],
            |row| row.get(0),
        )?;
        if seen {
            continue;
        }
        let place = next_sequence(&transaction)?;
        transaction.execute(
            "INSERT OR IGNORE INTO seen_commits (source, oid, sequence) VALUES (?1, ?2, ?3)",
            params![source.as_str(), oid, place],
        )?;
        recorded += 1;
        held += 1;
        if held == batch {
            transaction.commit()?;
            transaction = begin(store)?;
            held = 0;
        }
    }
    transaction.commit()?;
    Ok(recorded)
}

/// Step 4: the last seen tip of each listed ref.
fn write_tips(
    store: &FactoryStore,
    source: &RepositoryUrl,
    listed: &BTreeMap<String, Oid>,
) -> Result<(), ObserveError> {
    let transaction = begin(store)?;
    for (name, oid) in listed {
        write_tip(&transaction, source, name, *oid)?;
    }
    transaction.commit()?;
    Ok(())
}

fn write_tip(
    transaction: &Transaction<'_>,
    source: &RepositoryUrl,
    name: &str,
    oid: Oid,
) -> Result<(), ObserveError> {
    transaction.execute(
        "INSERT INTO seen_tips (source, ref, oid) VALUES (?1, ?2, ?3)
         ON CONFLICT (source, ref) DO UPDATE SET oid = excluded.oid",
        params![source.as_str(), name, oid.to_string()],
    )?;
    Ok(())
}

/// One ticket's branch that moved, and what to record for it (step 3).
struct Step<'a> {
    store: &'a FactoryStore,
    repository: &'a Repository,
    source: &'a RepositoryUrl,
    ticket: &'a ItemId,
    /// The branch's full ref name.
    name: &'a str,
    /// N.
    tip: Oid,
    /// The last seen tip, when there is one.
    last: Option<Oid>,
    /// P, the published primary's tip, when there is one.
    published: Option<Oid>,
    bounds: Bounds,
}

/// A comment file at N that was not seen before.
struct NewComment {
    id: ItemId,
    /// Whether it is a comment event.
    event: bool,
}

impl Step<'_> {
    /// Records the ticket's comments, its change event and its tip in one
    /// transaction, with a reader of its own and so bounds of its own, and
    /// gives how many comment events were recorded and whether a change event
    /// was.
    fn record(&self) -> Result<(usize, bool), ObserveError> {
        let reader = Reader::new(self.repository, self.bounds);
        let transaction = begin(self.store)?;
        let mut problem = false;
        let comments = match self.new_comments(&reader, &transaction)? {
            Ok(comments) => comments,
            Err(_) => {
                // The folder or a file cannot be read: no comment is taken
                // from it, and the ticket's work is in doubt.
                problem = true;
                Vec::new()
            }
        };
        let change = problem || self.changed(&reader).unwrap_or(true);
        let ticket = self.ticket.to_string();
        let mut events = 0;
        for comment in &comments {
            let place = next_sequence(&transaction)?;
            transaction.execute(
                "INSERT INTO seen_comments (source, ticket, comment, sequence)
                 VALUES (?1, ?2, ?3, ?4)",
                params![self.source.as_str(), ticket, comment.id.to_string(), place],
            )?;
            if comment.event {
                self.write_event(&transaction, "comment", &comment.id.to_string())?;
                events += 1;
            }
        }
        if change {
            self.write_event(&transaction, "change", &self.tip.to_string())?;
        }
        write_tip(&transaction, self.source, self.name, self.tip)?;
        transaction.commit()?;
        Ok((events, change))
    }

    fn write_event(
        &self,
        transaction: &Transaction<'_>,
        kind: &str,
        subject: &str,
    ) -> Result<(), ObserveError> {
        let place = next_sequence(transaction)?;
        transaction.execute(
            "INSERT INTO ticket_events (source, ticket, kind, subject, sequence)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                self.source.as_str(),
                self.ticket.to_string(),
                kind,
                subject,
                place
            ],
        )?;
        Ok(())
    }

    /// The comment files directly under the ticket's comment folder at N
    /// that the store has not seen, read with one tree lookup: regular files
    /// named `<ID>.md`. A file the store holds as published, or that is not
    /// a comment of the ticket, or whose `created_by` is at a factory
    /// address, is seen and no event. The inner error is a problem with the
    /// folder or a file.
    fn new_comments(
        &self,
        reader: &Reader<'_>,
        transaction: &Transaction<'_>,
    ) -> Result<Result<Vec<NewComment>, HistoryProblem>, ObserveError> {
        let found = match self.comment_files(reader) {
            Ok(found) => found,
            Err(problem) => return Ok(Err(problem)),
        };
        let ticket = self.ticket.to_string();
        let mut comments = Vec::new();
        for (id, blob) in found {
            let name = id.to_string();
            let seen: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM seen_comments
                               WHERE source = ?1 AND ticket = ?2 AND comment = ?3)",
                params![self.source.as_str(), ticket, name],
                |row| row.get(0),
            )?;
            if seen {
                continue;
            }
            let published: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM published_comments
                               WHERE source = ?1 AND ticket = ?2 AND comment = ?3)",
                params![self.source.as_str(), ticket, name],
                |row| row.get(0),
            )?;
            let event = if published {
                false
            } else {
                match self.is_a_persons(reader, &id, blob) {
                    Ok(event) => event,
                    Err(problem) => return Ok(Err(problem)),
                }
            };
            comments.push(NewComment { id, event });
        }
        Ok(Ok(comments))
    }

    /// The regular files `<ID>.md` directly in the folder at N, with their
    /// objects, in name order.
    fn comment_files(&self, reader: &Reader<'_>) -> Result<Vec<(ItemId, Oid)>, HistoryProblem> {
        let folder = format!(".manyhands/comments/{}", self.ticket);
        let Some(version) = lookup(reader, self.tip, folder.as_bytes())? else {
            return Ok(Vec::new());
        };
        if version.mode != FOLDER {
            return Ok(Vec::new());
        }
        let tree = reader.tree(version.id)?;
        let mut found = Vec::new();
        for entry in tree.iter() {
            if !is_regular(entry.filemode_raw() as u32) {
                continue;
            }
            let Some(stem) = entry.name().and_then(|name| name.strip_suffix(".md")) else {
                continue;
            };
            let Some(id) = stem
                .parse::<ItemId>()
                .ok()
                .filter(|id| id.to_string() == stem)
            else {
                continue;
            };
            found.push((id, entry.id()));
        }
        Ok(found)
    }

    /// Whether the comment file `blob` is a person's: it parses as a comment
    /// of the ticket at its own path and its `created_by` is not at a factory
    /// address. A file over the item bound, not UTF-8, missing from the clone
    /// or not such a comment is nobody's.
    fn is_a_persons(
        &self,
        reader: &Reader<'_>,
        id: &ItemId,
        blob: Oid,
    ) -> Result<bool, HistoryProblem> {
        let bytes = match reader.blob(blob, reader.item_bytes(), false) {
            Ok(bytes) => bytes,
            Err(HistoryProblem::TooLarge(_) | HistoryProblem::MissingObject(_)) => {
                return Ok(false);
            }
            Err(other) => return Err(other),
        };
        let Ok(text) = String::from_utf8(bytes) else {
            return Ok(false);
        };
        let path = format!(".manyhands/comments/{}/{id}.md", self.ticket);
        Ok(match parse_item(Path::new(&path), &text) {
            Ok(CanonicalItem::Comment(comment))
                if comment.item_id == *self.ticket && comment.id == *id =>
            {
                !comment
                    .created_by
                    .as_deref()
                    .is_some_and(at_a_factory_address)
            }
            _ => false,
        })
    }

    /// Whether the ticket's branch holds work of its own that the last seen
    /// tip (or, for a branch not seen before, its merge base with the primary)
    /// did not: the guard's rule 3 over O, N, B and M names a path that is
    /// neither the ticket's `ticket.md` nor in its comment folder. A judgement
    /// that cannot be made is the problem it ran into.
    fn changed(&self, reader: &Reader<'_>) -> Result<bool, HistoryProblem> {
        let Some(published) = self.published else {
            return Err(HistoryProblem::Unreadable(
                "the published primary has no tracking ref".to_owned(),
            ));
        };
        let b = merge_base(reader, self.tip, published)?;
        let o = self.last.unwrap_or(b);
        let m = merge_base(reader, o, b)?;
        let judged = judge(
            &snapshot(reader, o)?,
            &snapshot(reader, self.tip)?,
            &snapshot(reader, b)?,
            &snapshot(reader, m)?,
        );
        let own_file = format!(".manyhands/tickets/{}/ticket.md", self.ticket);
        let own_folder = format!(".manyhands/comments/{}/", self.ticket);
        Ok(judged
            .changes
            .iter()
            .any(|path| path != own_file.as_bytes() && !path.starts_with(own_folder.as_bytes())))
    }
}

/// Whether the identity `Name <address>` is at a factory address: the text in
/// its trailing angle brackets, by [`is_factory_address`].
fn at_a_factory_address(identity: &str) -> bool {
    identity
        .strip_suffix('>')
        .and_then(|rest| rest.rsplit_once('<'))
        .is_some_and(|(_, address)| is_factory_address(address))
}
