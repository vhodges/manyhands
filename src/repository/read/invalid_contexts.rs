//! The item worktrees that are not valid item contexts, as the reads present
//! them: an item whose own worktree or branch is broken exists and needs
//! repair, and every read of the item says so (see
//! `docs/plans/2026-12-27-item-reads-report-context-problems-design.md`).
//!
//! Nothing is read from such a worktree. Its row holds why it is invalid, what
//! kind of item its authoring branch says it is for, and the problems that
//! were found in it; the fixed guidance is chosen by the reason, and no stored
//! text is serialized.

use rusqlite::Connection;

use super::{
    IndexStateDto, ReadError, ResolvedRepository,
    dto::{ItemContextDto, ItemContextKind, ItemDto, ItemDtoKind, ProblemDto, TicketFieldsDto},
    items::{Presentation, invalid_context_problem_path, invalid_stored_data},
};
use crate::results::{ContextProblemReason, ProblemCode};

const WORKTREES_DIRECTORY: &str = ".manyhands/worktrees";

/// The folder of an item's own worktree, relative to the root.
pub(super) fn worktree_directory(id: &str) -> String {
    format!("{WORKTREES_DIRECTORY}/{id}")
}

/// An item worktree that is not a valid item context, and the problems the
/// reads present for it.
pub(super) struct InvalidItemContext {
    pub(super) id: String,
    /// The kind of item its authoring branch says; `None` for a stray
    /// directory that no branch names, which has no entry.
    pub(super) kind: Option<ItemDtoKind>,
    /// Its own `context_problem` first, then the problems kept from its
    /// validation, at paths inside the worktree's folder.
    pub(super) problems: Vec<ProblemDto>,
}

impl InvalidItemContext {
    /// The entry of an item that exists only on its authoring branch: its ID
    /// and kind, its problems, and nothing read from the broken worktree.
    /// `None` for a stray directory.
    pub(super) fn entry(
        &self,
        repo: &ResolvedRepository,
        index: &IndexStateDto,
    ) -> Option<ItemDto> {
        let kind = self.kind?;
        let branch = format!(
            "manyhands/{}/{}",
            match kind {
                ItemDtoKind::Ticket => "ticket",
                ItemDtoKind::Document => "document",
            },
            self.id
        );
        Some(ItemDto {
            id: Some(self.id.clone()),
            kind,
            path: worktree_directory(&self.id),
            title: None,
            ticket_type: None,
            status: None,
            project: None,
            team: None,
            fields: TicketFieldsDto::default(),
            closure: None,
            slug: None,
            parent: None,
            deps: Vec::new(),
            readiness: None,
            pull_request: None,
            merged_at: None,
            unknown_metadata: serde_json::Map::new(),
            body: None,
            source: None,
            observation: None,
            context: ItemContextDto {
                kind: ItemContextKind::Invalid,
                branch: Some(branch),
                worktree: repo.root().to_str()?.to_owned(),
                head_oid: None,
            },
            changed_at: None,
            change_source: None,
            problems: self.problems.clone(),
            index: index.clone(),
        })
    }

    /// Adds the problems to an item that is read from another context: the
    /// primary's copy of it.
    pub(super) fn add_problems_to(&self, item: &mut ItemDto) {
        for problem in &self.problems {
            if !item.problems.contains(problem) {
                item.problems.push(problem.clone());
            }
        }
    }
}

/// Every item worktree the index holds as not a valid item context, in item
/// ID order, when the reads present item contexts at all.
pub(super) fn stored_invalid_contexts(
    connection: &Connection,
    repo: &ResolvedRepository,
    presentation: &Presentation,
) -> Result<Vec<InvalidItemContext>, ReadError> {
    if !presentation.presents_item_contexts() {
        return Ok(Vec::new());
    }
    let mut contexts = connection.prepare(
        "SELECT id, item_id, item_kind FROM contexts
          WHERE repository_id = ?1 AND kind = 'invalid' AND item_id IS NOT NULL
          ORDER BY item_id ASC, id ASC",
    )?;
    let rows = contexts
        .query_map([repo.registration_id()], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut problems = connection
        .prepare("SELECT code, path, reason FROM problems WHERE context_id = ?1 ORDER BY id ASC")?;
    let mut invalid = Vec::new();
    for (context_id, id, kind) in rows {
        let kind = match kind.as_deref() {
            None => None,
            Some("ticket") => Some(ItemDtoKind::Ticket),
            Some("document") => Some(ItemDtoKind::Document),
            Some(_) => return Err(invalid_stored_data()),
        };
        let held = operation_holds(connection, repo.registration_id(), &id)?;
        let folder = worktree_directory(&id);
        let stored = problems
            .query_map([context_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut own = Vec::new();
        let mut kept = Vec::new();
        for (code, path, reason) in stored {
            let code = ProblemCode::from_stored(&code);
            let path = Some(invalid_context_problem_path(&folder, path.as_deref()));
            if code == ProblemCode::ContextProblem {
                own.push(ProblemDto {
                    code,
                    path,
                    target_id: None,
                    reason: held
                        .then_some(ContextProblemReason::OperationPending)
                        .or_else(|| {
                            reason
                                .as_deref()
                                .and_then(ContextProblemReason::from_stored)
                        }),
                });
            } else {
                kept.push(ProblemDto {
                    code,
                    path,
                    target_id: None,
                    reason: None,
                });
            }
        }
        own.extend(kept);
        invalid.push(InvalidItemContext {
            id,
            kind,
            problems: own,
        });
    }
    Ok(invalid)
}

/// Whether an unfinished Manyhands operation holds the item's worktree: its
/// close, withdraw, branch, promote or cleanup record, its context retirement
/// a poll's materialization of it, a context release that removed its
/// worktree or a context made or materialized and not finished. Decided when the index is read, since
/// an operation can end without the context being observed again.
pub(super) fn operation_holds(
    connection: &Connection,
    registration_id: i64,
    item_id: &str,
) -> rusqlite::Result<bool> {
    const HELD: [&str; 6] = [
        "SELECT EXISTS(SELECT 1 FROM ticket_closures WHERE repository_id = ?1 AND item_id = ?2
                        AND step NOT IN ('complete', 'abandoned', 'superseded'))",
        "SELECT EXISTS(SELECT 1 FROM document_promotions WHERE repository_id = ?1 AND item_id = ?2
                        AND step NOT IN ('complete', 'abandoned', 'superseded'))",
        "SELECT EXISTS(SELECT 1 FROM context_retirement_records WHERE repository_id = ?1
                        AND item_id = ?2 AND phase NOT IN ('complete', 'refused', 'abandoned'))",
        "SELECT EXISTS(SELECT 1 FROM remote_poll_materializations WHERE repository_id = ?1
                        AND item_id = ?2 AND step != 'complete')",
        // A release that removed the worktree and has not deleted the branch.
        "SELECT EXISTS(SELECT 1 FROM operation_records WHERE repository_id = ?1
                        AND action = 'release_context' AND state != 'completed'
                        AND target LIKE 'authoring-context-v1/%/' || ?2 || '/Release')",
        // A context made or materialized and not finished: a branch made
        // and no worktree yet. A refused one is rejected and holds nothing.
        "SELECT EXISTS(SELECT 1 FROM operation_records WHERE repository_id = ?1
                        AND action = 'prepare_context' AND state != 'completed'
                        AND completed_step IS NOT 'rejected'
                        AND target LIKE 'authoring-context-v1/%/' || ?2 || '/%')",
    ];
    for statement in HELD {
        if connection.query_row(
            statement,
            rusqlite::params![registration_id, item_id],
            |row| row.get::<_, bool>(0),
        )? {
            return Ok(true);
        }
    }
    Ok(false)
}
