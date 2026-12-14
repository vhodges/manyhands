//! What the scheduler does with what it hears: a poll's answer and a
//! reconfiguration (D6 design B3, R-10, R-11). See `entity` for the rest.

use std::{collections::BTreeSet, path::PathBuf};

use gpui_kit::Context;

use super::{entity::Scheduler, reconfigure::Scope, registration};
use crate::desktop::{
    model::polling::{CancelCause, PollAttempt, Reason, Root},
    services::{
        requests::{Intent, Lane},
        scheduler::apply,
        setup_poll::Inspected,
    },
};

impl Scheduler {
    /// Applies the oldest unapplied answer after a fresh read of the row.
    pub(super) fn next_answer(&mut self, cx: &mut Context<Self>) {
        if self.answering {
            return;
        }
        let Some((root, attempt)) = self.answers.pop_front() else {
            return;
        };
        self.answering = true;
        // The read of the repository's setup link, after the answer, takes
        // its place in the sequence of the registration reads (R-39, R-44).
        self.reads += 1;
        let sequence = self.reads;
        let backend = self.backend.clone();
        cx.spawn(async move |this, cx| {
            let (status, inspected) = cx
                .background_executor()
                .spawn(async move {
                    let status = registration::status_of(backend.as_ref(), &root);
                    let inspected = backend.inspected(std::path::Path::new(&root));
                    (status, inspected)
                })
                .await;
            let _ = this.update(cx, |scheduler, cx| {
                scheduler.answered(attempt, status, (sequence, inspected), cx)
            });
        })
        .detach();
    }

    /// A poll's answer, with `polling_status` read after it (`None` when
    /// the read failed): the record settles on its `active_operation_id`
    /// and the model moves (R-31, A4).
    pub(super) fn answered(
        &mut self,
        attempt: PollAttempt,
        status: Option<manyhands::repository::PollingStatusDto>,
        (sequence, inspected): (u64, Option<Inspected>),
        cx: &mut Context<Self>,
    ) {
        let now = self.clock.now();
        let launched_at = self.launched_at.unwrap_or(now.utc);
        let root = attempt.root.clone();
        let active = registration::active_of(status.as_ref());
        let summary = apply(
            &mut self.schedule,
            &mut self.store,
            &now,
            &attempt,
            active,
            launched_at,
        );
        // The same read shows how the library stored this check's outcome.
        if self.schedule.repo(&root).is_some()
            && let Some(status) = &status
        {
            self.keep_stored(&root, status.latest_outcome);
        }
        self.schedule.keep_inspected(&root, sequence, inspected);
        // The read just made is the freshest policy there is: a repository
        // the answer left stale takes it at once.
        if self.schedule.repo(&root).is_some_and(|repo| repo.stale)
            && let Some(status) = &status
        {
            self.schedule
                .set_policy(&root, registration::policy_of(status));
        }
        if let Some(summary) = summary {
            if summary.changed() {
                // Every tab of the repository reads again (R-10, Fact 17).
                let changed = root.clone();
                let _ = self
                    .operations
                    .update(cx, |operations, cx| operations.brought_in(changed, cx));
            }
            if summary.index_pending {
                self.refresh_index(&root);
            }
            // The loop queues behind R-10's refresh. A cancelled or
            // interrupted attempt reports nothing to retire, and a replayed
            // old terminal row is no attempt at all (L-1).
            self.retire_after(&root, &summary.retire, cx);
        }
        self.answering = false;
        self.publish(cx);
        self.next_answer(cx);
        self.tick(cx);
    }

    /// One background `IndexRefresh` for a poll that completed without its
    /// index refresh (R-10), unless one of the repository is queued.
    pub(super) fn refresh_index(&self, root: &Root) {
        let root = PathBuf::from(root);
        let queued = self.worker.in_flight(
            |intent| matches!(intent, Intent::IndexRefresh { root: queued } if *queued == root),
        );
        if !queued {
            self.worker
                .submit(Intent::IndexRefresh { root }, Lane::Background, None, None);
        }
    }

    // Reconfiguration (R-11).

    /// The repositories a reconfiguration reaches (`reconfigure`'s rule).
    pub(super) fn reached(&self, scope: &Scope) -> Vec<Root> {
        let mut roots = BTreeSet::new();
        match scope {
            Scope::Repository { root, .. } => {
                roots.insert(root.clone());
            }
            Scope::Host { root, authority } => {
                roots.insert(root.clone());
                // Every scheduled repository reached at that host, and any
                // whose host is not known (an over-approximation costs a
                // cancel and a re-poll).
                roots.extend(
                    self.authorities
                        .iter()
                        .filter(|(_, held)| held.as_ref().is_none_or(|held| held == authority))
                        .map(|(root, _)| root.clone()),
                );
                for entry in self.schedule.attention() {
                    if matches!(&entry.reason, Reason::HostUnapproved(held) if held == authority) {
                        roots.extend(entry.roots);
                    }
                }
            }
            Scope::Keys => roots.extend(self.known.iter().cloned()),
        }
        roots.into_iter().collect()
    }

    /// The change was submitted: the loops of the repositories it reaches
    /// are dropped whole, and so are the retirements queued for them (R-11,
    /// RT-10). A retirement already running is never signalled: stopped
    /// part-way it would leave its item pending (decision 28). It answers
    /// on its own and finds no loop.
    pub(super) fn drop_queued_retirements(&mut self, roots: &[Root], cx: &mut Context<Self>) {
        for root in roots {
            let path = PathBuf::from(root);
            self.worker.cancel_queued(
                |intent| matches!(intent, Intent::ContextRetire { root, .. } if *root == path),
            );
            self.end_loop(root, cx);
        }
    }

    /// The change finished: the polls of the repositories it reaches are
    /// cancelled, their attention is cleared and their policies and remotes
    /// are read again, so they re-arm. A removal drops the schedule. A
    /// stored pause is the library's, so a re-added remote leaves it alone.
    pub(super) fn reconfigured(&mut self, scope: Scope, succeeded: bool, cx: &mut Context<Self>) {
        let reached = self.reached(&scope);
        let gone = match &scope {
            Scope::Repository { root, gone: true } => Some(root.clone()),
            _ => None,
        };
        let in_flight = reached.iter().any(|root| {
            self.schedule
                .repo(root)
                .is_some_and(|repo| repo.in_flight())
        });
        if in_flight {
            // It answers `Cancelled(Reconfiguration)`. A poll still queued
            // is not running to cancel; it answers whatever it finds, and
            // the policy, stale, is read again after it.
            self.worker.ask_poll_cancel(CancelCause::Reconfiguration);
        }
        // A loop that began after the change was submitted ends when it
        // finishes (RT-10).
        for root in &reached {
            self.end_loop(root, cx);
            self.schedule.reconfigure(root);
        }
        if let Some(root) = &gone {
            self.forget(root, cx);
        }
        if succeeded {
            self.send_awaited_checks(&reached, gone.as_ref());
        }
        let reread = reached
            .into_iter()
            .filter(|root| Some(root) != gone.as_ref())
            .collect();
        self.read_registrations(reread, cx);
    }
}
