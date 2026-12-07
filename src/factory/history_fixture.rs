//! Repositories for the history and guard tables.
//!
//! A fresh [`World`] per row, so that a planted file or a cached object never
//! leaks into the next. Commits are written with `Odb::write`, which checks
//! nothing, so any author, committer, time and parent is possible; their trees
//! come from an `Index` fed by `Repository::blob`. A check after
//! [`World::remove_object`] runs on [`World::reopen`]: libgit2 answers from
//! its object cache before it looks at the files. Nothing here reads the
//! developer's Git identity, and every time is a fixed number.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};

use git2::{Index, IndexEntry, IndexTime, ObjectType, Oid, Repository};
use tempfile::TempDir;
use time::OffsetDateTime;

use super::{
    AGENTS_DIRECTORY, AgentDefinition, FactoryIdentity, GuardInput, RunWindow, WORKFLOW_PATH,
    Workflow, parse_agent, parse_workflow,
};
use crate::canonical::ItemId;

/// A regular file's mode.
pub(super) const REGULAR: u32 = 0o100644;

/// The remote the guard's clone publishes to.
pub(super) const REMOTE: &str = "origin";

/// A person, who made every commit the worker did not.
pub(super) const PERSON: (&str, &str) = ("Ada", "ada@example.com");

/// The run's first and last second.
pub(super) const BEGAN: i64 = 1000;
pub(super) const ENDED: i64 = 2000;

/// The RFC's example workflow without `serves` and queues.
pub(super) const WORKFLOW: &str = "statuses = [\"open\", \"implementing\", \"waiting\", \
    \"review_ready\", \"changes_requested\", \"review_passed\", \"merge_approved\", \
    \"merge_ready\"]\n\
    approval = \"merge_approved\"\n\
    reserved_statuses = []\n\
    reserved_fields = [\"priority\"]\n\
    \n\
    [actions]\n\
    waiting = \"notify\"\n\
    review_passed = \"notify\"\n\
    merge_ready = \"close\"\n";

/// [`WORKFLOW`] without `reserved_fields`: the agent may change a ticket's
/// `priority`.
pub(super) fn workflow_without_priority() -> Workflow {
    let text = WORKFLOW.replace("reserved_fields = [\"priority\"]", "reserved_fields = []");
    parse_workflow(WORKFLOW_PATH, &text).expect("a valid workflow")
}

/// A path with its new bytes and mode, or `None` to remove it.
pub(super) type Edit<'a> = (&'a str, Option<(&'a [u8], u32)>);

/// A commit to write. Its tree is `tree`, or else `base`'s with `edits`
/// applied (an empty tree without a base).
#[derive(Clone, Copy)]
pub(super) struct CommitSpec<'a> {
    /// A name and an address.
    pub(super) author: (&'a str, &'a str),
    pub(super) committer: (&'a str, &'a str),
    pub(super) author_time: i64,
    pub(super) commit_time: i64,
    pub(super) message: &'a [u8],
    pub(super) parents: &'a [Oid],
    pub(super) base: Option<Oid>,
    pub(super) edits: &'a [Edit<'a>],
    pub(super) tree: Option<Oid>,
}

impl Default for CommitSpec<'_> {
    /// A person's parentless commit at second 0 with an empty tree.
    fn default() -> Self {
        CommitSpec {
            author: PERSON,
            committer: PERSON,
            author_time: 0,
            commit_time: 0,
            message: b"fixture",
            parents: &[],
            base: None,
            edits: &[],
            tree: None,
        }
    }
}

/// A repository in a temporary directory.
pub(super) struct World {
    directory: TempDir,
    pub(super) repository: Repository,
}

impl World {
    pub(super) fn new() -> World {
        let directory = TempDir::new().unwrap();
        let repository = Repository::init(directory.path()).unwrap();
        World {
            directory,
            repository,
        }
    }

    /// Writes the commit `spec` describes and returns its ID.
    pub(super) fn commit(&self, spec: &CommitSpec<'_>) -> Oid {
        let tree = match spec.tree {
            Some(tree) => tree,
            None => self.tree(spec.base, spec.edits),
        };
        let mut text = Vec::new();
        writeln!(text, "tree {tree}").unwrap();
        for parent in spec.parents {
            writeln!(text, "parent {parent}").unwrap();
        }
        let (name, email) = spec.author;
        writeln!(text, "author {name} <{email}> {} +0000", spec.author_time).unwrap();
        let (name, email) = spec.committer;
        writeln!(
            text,
            "committer {name} <{email}> {} +0000",
            spec.commit_time
        )
        .unwrap();
        writeln!(text).unwrap();
        text.extend_from_slice(spec.message);
        self.repository
            .odb()
            .unwrap()
            .write(ObjectType::Commit, &text)
            .unwrap()
    }

    /// The tree of `base` (or an empty one) with `edits` applied.
    fn tree(&self, base: Option<Oid>, edits: &[Edit<'_>]) -> Oid {
        let mut index = Index::new().unwrap();
        if let Some(base) = base {
            let tree = self.repository.find_commit(base).unwrap().tree().unwrap();
            index.read_tree(&tree).unwrap();
        }
        for (path, edit) in edits {
            match edit {
                Some((bytes, mode)) => {
                    let entry = IndexEntry {
                        ctime: IndexTime::new(0, 0),
                        mtime: IndexTime::new(0, 0),
                        dev: 0,
                        ino: 0,
                        mode: *mode,
                        uid: 0,
                        gid: 0,
                        file_size: bytes.len() as u32,
                        id: self.repository.blob(bytes).unwrap(),
                        flags: 0,
                        flags_extended: 0,
                        path: path.as_bytes().to_vec(),
                    };
                    index.add(&entry).unwrap();
                }
                None => index.remove_path(Path::new(path)).unwrap(),
            }
        }
        index.write_tree_to(&self.repository).unwrap()
    }

    /// A tree of `entries` (name, raw mode, object), written with `Odb::write`,
    /// which checks nothing: any name, mode and object goes in, `.git` and `..`
    /// included. With `ordered` the entries are put in Git's order (a folder's
    /// name compared as if it ended in `/`); without it they stay as given, for
    /// a tree that is out of order or names one entry twice.
    pub(super) fn raw_tree(&self, entries: &[(&[u8], u32, Oid)], ordered: bool) -> Oid {
        let mut entries = entries.to_vec();
        if ordered {
            entries.sort_by_key(|(name, mode, _)| {
                let mut key = name.to_vec();
                if *mode == 0o040000 {
                    key.push(b'/');
                }
                key
            });
        }
        let mut bytes = Vec::new();
        for (name, mode, oid) in entries {
            write!(bytes, "{mode:o} ").unwrap();
            bytes.extend_from_slice(name);
            bytes.push(0);
            bytes.extend_from_slice(oid.as_bytes());
        }
        self.repository
            .odb()
            .unwrap()
            .write(ObjectType::Tree, &bytes)
            .unwrap()
    }

    /// A tree object of exactly `bytes`, whatever they say.
    pub(super) fn write_tree_bytes(&self, bytes: &[u8]) -> Oid {
        self.repository
            .odb()
            .unwrap()
            .write(ObjectType::Tree, bytes)
            .unwrap()
    }

    /// A tree of `count` entries, each naming a blob of its own, so that two
    /// calls with another `tag` give two distinct trees.
    pub(super) fn wide_tree(&self, tag: &str, count: usize) -> Oid {
        let names: Vec<(String, Oid)> = (0..count)
            .map(|number| {
                (
                    format!("n{number:03}"),
                    self.repository
                        .blob(format!("{tag}-{number}").as_bytes())
                        .unwrap(),
                )
            })
            .collect();
        let entries: Vec<(&[u8], u32, Oid)> = names
            .iter()
            .map(|(name, blob)| (name.as_bytes(), REGULAR, *blob))
            .collect();
        self.raw_tree(&entries, true)
    }

    /// Moves the objects `oids` out of their loose files into one pack, as a
    /// worker's objects arrive in the clone. Reading them afterwards needs a
    /// handle that has not cached them: [`World::reopen`].
    pub(super) fn pack(&self, oids: &[Oid]) {
        let mut builder = self.repository.packbuilder().unwrap();
        for oid in oids {
            builder.insert_object(*oid, None).unwrap();
        }
        let mut buffer = git2::Buf::new();
        builder.write_buf(&mut buffer).unwrap();
        let odb = self.repository.odb().unwrap();
        let mut writer = odb.packwriter().unwrap();
        writer.write_all(&buffer).unwrap();
        writer.commit().unwrap();
        for oid in oids {
            self.remove_object(*oid);
        }
    }

    /// Points the ref `name` at `oid`.
    pub(super) fn set_ref(&self, name: &str, oid: Oid) {
        self.repository
            .reference(name, oid, true, "fixture")
            .unwrap();
    }

    /// Makes the reference `name` a symbolic one, naming the reference
    /// `target`.
    pub(super) fn set_symbolic_ref(&self, name: &str, target: &str) {
        self.repository
            .reference_symbolic(name, target, true, "fixture")
            .unwrap();
    }

    /// Writes `bytes` to `path` under the Git directory.
    pub(super) fn plant(&self, path: &str, bytes: &[u8]) {
        let path = self.repository.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    /// Deletes the loose file of `oid`. Handles that have read it keep it in
    /// their cache; [`World::reopen`] gives one that has not.
    pub(super) fn remove_object(&self, oid: Oid) {
        let hex = oid.to_string();
        let path = self
            .repository
            .path()
            .join("objects")
            .join(&hex[..2])
            .join(&hex[2..]);
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        // Git writes its objects read-only, which stops deleting one on
        // Windows.
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&path, permissions).unwrap();
        fs::remove_file(path).unwrap();
    }

    /// A new handle on the repository, with an empty object cache.
    pub(super) fn reopen(&self) -> Repository {
        Repository::open(self.directory.path()).unwrap()
    }
}

/// The ID with a ULID time of `seconds` and a random part of `number`.
pub(super) fn item_id(seconds: i64, number: u128) -> ItemId {
    ulid::Ulid::from_parts(seconds as u64 * 1000, number)
        .to_string()
        .parse()
        .unwrap()
}

/// A conforming ticket file for `id` at `status`.
pub(super) fn ticket_text(id: &ItemId, status: &str) -> String {
    format!(
        "---\nid: {id}\ntitle: A ticket\ntype: task\nstatus: {status}\n\
         manyhands_managed: true\nmanyhands_kind: ticket\n---\nThe body.\n"
    )
}

/// A conforming comment on the item `item`, written by `created_by` at second
/// `created_at`, answering `parent` when it names one.
pub(super) fn comment_text(
    id: &ItemId,
    item: &ItemId,
    parent: Option<&ItemId>,
    created_at: i64,
    created_by: &str,
) -> String {
    let created_at = OffsetDateTime::from_unix_timestamp(created_at)
        .unwrap()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let parent = parent
        .map(|parent| format!("parent_id: {parent}\n"))
        .unwrap_or_default();
    format!(
        "---\nid: {id}\nitem_id: {item}\n{parent}created_at: {created_at}\n\
         created_by: {created_by}\nmanyhands_managed: true\nmanyhands_kind: comment\n---\n\
         A comment.\n"
    )
}

/// The path of the comment `id` on the item `item`.
pub(super) fn comment_path(item: &ItemId, id: &ItemId) -> String {
    format!(".manyhands/comments/{item}/{id}.md")
}

/// A managed document with the ID `id` and the text `body`.
pub(super) fn document_text(id: &ItemId, body: &str) -> String {
    format!(
        "---\nid: {id}\ntitle: A document\nmanyhands_managed: true\n\
         manyhands_kind: document\n---\n{body}\n"
    )
}

/// The path of the ticket `id`'s `ticket.md`.
pub(super) fn ticket_path(id: &ItemId) -> String {
    format!(".manyhands/tickets/{id}/ticket.md")
}

/// The name of the ticket `id`'s branch.
pub(super) fn ticket_branch(id: &ItemId) -> String {
    format!("refs/heads/manyhands/ticket/{id}")
}

/// A valid agent that may set the statuses `may_set`.
pub(super) fn agent(may_set: &[&str]) -> AgentDefinition {
    let text = format!(
        "---\nharness: claude\nmay_set: [{}]\ntake:\n  - queue: [implementation]\n---\n\
         Work on {{ticket}} in {{worktree}}.\n",
        may_set.join(", ")
    );
    parse_agent(&format!("{AGENTS_DIRECTORY}/implementer-1.md"), &text).expect("a valid agent")
}

/// A run every rule of the guard passes (the Cycle's clean-run rule): the
/// ticket's branch published at S, a conforming `ticket.md` at status
/// `implementing`, and a worker's commit T on S that adds a file, with every
/// new commit's committer time and every new ID's ULID time inside the run.
/// A row changes what it is about.
pub(super) struct Run {
    pub(super) world: World,
    pub(super) ticket: ItemId,
    pub(super) primary: String,
    /// The published primary's tip.
    pub(super) p: Oid,
    /// The commit the worker was given.
    pub(super) s: Oid,
    /// The worker's tip.
    pub(super) t: Oid,
    pub(super) given: BTreeMap<String, Oid>,
    pub(super) returned: Vec<(String, Oid)>,
    pub(super) worker: FactoryIdentity,
    pub(super) workflow: Workflow,
    pub(super) agent: AgentDefinition,
    pub(super) known_ids: BTreeSet<ItemId>,
}

impl Run {
    pub(super) fn new() -> Run {
        let world = World::new();
        let ticket = item_id(500, 1);
        let ticket_file = ticket_text(&ticket, "implementing");
        let p = world.commit(&CommitSpec {
            author_time: 100,
            commit_time: 100,
            message: b"primary",
            edits: &[("README.md", Some((b"readme\n", REGULAR)))],
            ..CommitSpec::default()
        });
        let s = world.commit(&CommitSpec {
            author_time: 500,
            commit_time: 500,
            message: b"given",
            parents: &[p],
            base: Some(p),
            edits: &[(
                &ticket_path(&ticket),
                Some((ticket_file.as_bytes(), REGULAR)),
            )],
            ..CommitSpec::default()
        });
        world.set_ref(&format!("refs/remotes/{REMOTE}/main"), p);
        world.set_ref(
            &format!("refs/remotes/{REMOTE}/manyhands/ticket/{ticket}"),
            s,
        );
        let mut run = Run {
            world,
            primary: "main".to_owned(),
            p,
            s,
            t: s,
            given: BTreeMap::from([(ticket_branch(&ticket), s)]),
            returned: Vec::new(),
            worker: FactoryIdentity::worker("implementer-1"),
            workflow: parse_workflow(WORKFLOW_PATH, WORKFLOW).expect("a valid workflow"),
            agent: agent(&["implementing", "waiting", "review_ready"]),
            known_ids: BTreeSet::new(),
            ticket,
        };
        run.t = run.worker_commit(&[s], &[("src/work.txt", Some((b"work\n", REGULAR)))]);
        run.returned = vec![(run.branch(), run.t)];
        run
    }

    /// The name of the assigned ticket's branch.
    pub(super) fn branch(&self) -> String {
        ticket_branch(&self.ticket)
    }

    /// The remote-tracking ref of the assigned ticket's published branch.
    pub(super) fn published_branch(&self) -> String {
        format!("refs/remotes/{REMOTE}/manyhands/ticket/{}", self.ticket)
    }

    /// The spec of a commit by the worker inside the run, on the first parent
    /// with `edits`: a row changes the field it is about.
    pub(super) fn worker_spec<'a>(
        &'a self,
        parents: &'a [Oid],
        edits: &'a [Edit<'a>],
    ) -> CommitSpec<'a> {
        let worker = (self.worker.name.as_str(), self.worker.email.as_str());
        CommitSpec {
            author: worker,
            committer: worker,
            author_time: 1500,
            commit_time: 1500,
            message: b"work",
            parents,
            base: parents.first().copied(),
            edits,
            tree: None,
        }
    }

    /// A commit by the worker inside the run, on the first parent with
    /// `edits`.
    pub(super) fn worker_commit(&self, parents: &[Oid], edits: &[Edit<'_>]) -> Oid {
        self.world.commit(&self.worker_spec(parents, edits))
    }

    /// The tip of a new ticket's branch: a worker's commit on the primary
    /// that adds the ticket's `ticket.md` at status `open`.
    pub(super) fn new_ticket(&self, id: &ItemId) -> Oid {
        let text = ticket_text(id, "open");
        self.worker_commit(
            &[self.p],
            &[(&ticket_path(id), Some((text.as_bytes(), REGULAR)))],
        )
    }

    pub(super) fn window() -> RunWindow {
        RunWindow {
            began: OffsetDateTime::from_unix_timestamp(BEGAN).unwrap(),
            ended: OffsetDateTime::from_unix_timestamp(ENDED).unwrap(),
        }
    }

    pub(super) fn input(&self) -> GuardInput<'_> {
        GuardInput {
            ticket: &self.ticket,
            remote: REMOTE,
            primary: &self.primary,
            given: &self.given,
            returned: &self.returned,
            worker: &self.worker,
            run: Run::window(),
            workflow: &self.workflow,
            agent: &self.agent,
            known_ids: &self.known_ids,
        }
    }
}
