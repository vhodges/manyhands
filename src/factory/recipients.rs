//! Who a ticket's notices are for (Cycle 06c, K-7, design Part E).
//!
//! A ticket's person is its assignee, read from its file at the published
//! branch tip or, when that branch is gone, at the published primary; else
//! the owner of its queue in the repository's approved workflow; else the
//! operator. An assignee or owner that is not a valid identity is passed
//! over, and a ticket whose file is at neither is the operator's (R-33): a
//! notice is never left owed for want of a person.

use std::collections::BTreeMap;

use git2::Repository;

use super::Workflow;
use super::run::{Repo, file_at, parse_ticket, ticket_path};
use crate::canonical::ItemId;
use crate::canonical::fields::{is_valid_identity, ticket_fields};

/// The identity `ticket` is told to as its person: its assignee, else the
/// owner of its queue in `workflows`' entry for the repository, else
/// `operator`.
pub(super) fn person(
    git: &Repository,
    repo: &Repo,
    ticket: &ItemId,
    workflows: &BTreeMap<String, Workflow>,
    operator: &str,
) -> String {
    let path = ticket_path(ticket);
    let text = file_at(git, &repo.published_branch(ticket), &path)
        .or_else(|| file_at(git, &repo.published_primary(), &path));
    let Some(file) = text.and_then(|text| parse_ticket(ticket, &text)) else {
        return operator.to_owned();
    };
    let fields = ticket_fields(&file);
    if let Some(assignee) = fields
        .assignee
        .filter(|identity| is_valid_identity(identity))
    {
        return assignee;
    }
    fields
        .queue
        .and_then(|queue| {
            workflows
                .get(&repo.name)?
                .queues
                .iter()
                .find(|definition| definition.name == queue)
                .map(|definition| definition.owner.clone())
        })
        .filter(|owner| is_valid_identity(owner))
        .unwrap_or_else(|| operator.to_owned())
}
