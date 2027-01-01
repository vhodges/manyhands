//! Re-entry: a call that finds an accepted record of its own request. An
//! earlier call of the request started and its end was not recorded.

use std::path::Path;

use crate::results::{Envelope, ResultCode};

use super::{
    super::{
        Publication, RepositoryService,
        recovery::{FinalKind, JournalRow},
    },
    bind::{Accepted, Answer, Binding, EndedWithoutCheckpoint, Ran, Standing},
    command::PublicationGate,
    confirm,
    dto::MutationDataDto,
    progress::Session,
    records::RequestRecord,
    reply::{Reply, RequestIdentity},
    setup_gate,
};

/// How a call that re-enters an accepted record takes it, decided from the
/// operation's journal row as it was before the call and from what the
/// binding says of a row that ended without a checkpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reentry {
    /// The record is released and the call is run as a new request.
    AsNew,
    /// As `AsNew`, once the binding has said that the setting the
    /// request would change has not moved since it was accepted. Where
    /// it has, the request is settled with the binding's answer.
    NewUnlessMoved,
    /// The record is kept: the binding reads its evidence, and the request
    /// is continued or answered from what its operation did.
    AsRecorded,
}

impl Reentry {
    fn of(journal: &JournalRow, rule: EndedWithoutCheckpoint) -> Self {
        match journal {
            JournalRow::Final {
                kind: FinalKind::Completed,
                owes_work: false,
                checkpointed: false,
            } => match rule {
                EndedWithoutCheckpoint::DidNothing => Self::AsNew,
                EndedWithoutCheckpoint::DidNothingToASetting => Self::NewUnlessMoved,
                // Handled as a row that has its checkpoint step is handled:
                // the record is kept and the binding re-enters it.
                EndedWithoutCheckpoint::SaysNothing => Self::AsRecorded,
            },
            JournalRow::Absent
            | JournalRow::Pending(_)
            | JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            } => Self::AsRecorded,
        }
    }
}

impl RepositoryService {
    /// An accepted record matches this call: an earlier call of the
    /// request started and its end was not recorded. `None` when the
    /// record was settled between the look that found it and this.
    ///
    /// The call raises the record's attempt, so that it is the one call
    /// that may settle it: a call that entered before it and is still
    /// running reports what it did and changes nothing. The caller's
    /// token is not checked again. Then, in order:
    ///
    /// 1. The operation's journal row is read here, as it is before this
    ///    call. A row that cannot be read answers the call and leaves the
    ///    record as it is.
    /// 2. For a command the publication gate refuses, the registration's
    ///    setting is read: off answers `publication_off` and runs nothing
    ///    (a record with no operation row is deleted, one an earlier
    ///    attempt left a row for stays accepted), and a setting that cannot
    ///    be read answers with the read's error and keeps the record.
    /// 3. When the row is final, completed, owes no work and never
    ///    reached a checkpoint, and the binding says such a row did
    ///    nothing, the record is released and `None` is returned: the
    ///    next look finds no record and runs the call as a new request.
    ///    A binding that says the row tells it nothing goes on as for any
    ///    other final row.
    /// 4. The binding sets up its domain call and reads what the
    ///    repository shows of the request since the recorded position.
    ///    What cannot be read answers the call and leaves the record as
    ///    it is. The binding may answer here with no domain call: the
    ///    ticket binding finishes a request whose operation has completed
    ///    and whose own commit is in range, and answers
    ///    `external_change` when someone else has committed other
    ///    content to the path since.
    /// 5. Otherwise the domain operation is called under the recorded
    ///    operation ID and expectation. This is the only way the work is
    ///    continued: only the domain completes its row and its hand-off.
    /// 6. What is reported comes from the evidence read before and after
    ///    that call, and the record is settled as a first call's is.
    pub(super) fn reenter(
        &self,
        binding: &mut dyn Binding,
        identity: &RequestIdentity,
        record: &RequestRecord,
        session: &dyn Session,
    ) -> Option<Envelope<MutationDataDto>> {
        let attempt = match self
            .enter_request_waiting(Some(Path::new(record.scope.as_str())), record.request_id)
        {
            Ok(Some(attempt)) => attempt,
            Ok(None) => return None,
            // The record is accepted and was not entered.
            Err(error) => {
                return Some(Reply { binding, identity }.not_entered(Answer::of_read(&error)));
            }
        };
        let Some(accepted) = Accepted::of_record(record, attempt) else {
            return Some(
                Reply { binding, identity }.not_entered(Answer::stopped(ResultCode::InternalError)),
            );
        };
        // The row as it is before this call: its state afterwards proves
        // nothing about an earlier attempt.
        let journal = match accepted.read_journal_row(self) {
            Ok(journal) => journal,
            Err(error) => {
                let ran = Ran {
                    answer: Answer::of_read(&error),
                    standing: Standing::Stopped { journal: None },
                };
                return Some(self.settled(&Reply { binding, identity }, &accepted, ran));
            }
        };
        // A request accepted while its registration published, sent again
        // after the root was registered with publication off (decision 10):
        // nothing runs. With no operation row the record is deleted and the
        // next send meets the first call's gate; a row an earlier attempt
        // left keeps it accepted (R-32). A setting that cannot be read
        // answers as the other reads here do and keeps the record.
        if binding.command().publication_gate() == PublicationGate::Refused
            && let Some(root) = setup_gate::root_of(binding.place())
        {
            let refused = match self.registration_publication(root) {
                Ok(Some(Publication::Off)) => Some(Ran {
                    answer: Answer::stopped(ResultCode::PublicationOff),
                    standing: Standing::NotRun {
                        journal: journal.clone(),
                    },
                }),
                Ok(Some(Publication::On) | None) => None,
                Err(error) => Some(Ran {
                    answer: Answer::of_read(&error),
                    standing: Standing::Stopped { journal: None },
                }),
            };
            if let Some(ran) = refused {
                return Some(self.settled(&Reply { binding, identity }, &accepted, ran));
            }
        }
        let moved = match Reentry::of(&journal, binding.ended_without_checkpoint()) {
            // The operation ended before its checkpoint: it stopped or was
            // refused with nothing in flight. Had that answer not been
            // lost, settling would have deleted the record. It is deleted
            // now, with this call's attempt, and the request is taken as
            // new on the next look: a new operation ID, the token check
            // and the already-applied rule. The old row is final and is
            // left alone; calling the domain on it again would record a
            // checkpoint on a row that never had one, and a later retry
            // could then take another request's commit for this one's.
            //
            // A command that changes a setting has no token to guard that
            // second run, so its binding is asked first whether the
            // setting has moved since the request was accepted. Where it
            // has, the request is settled with the binding's answer and
            // its record is not released: released, the same request
            // sent once more would put its choice over the later one.
            Reentry::AsNew => Some(None),
            Reentry::NewUnlessMoved => Some(binding.moved(self, &accepted)),
            Reentry::AsRecorded => None,
        };
        match moved {
            Some(Some(ran)) => {
                return Some(self.settled(&Reply { binding, identity }, &accepted, ran));
            }
            Some(None) => {
                return match self.delete_request(accepted.request_id, accepted.attempt) {
                    Ok(_) => None,
                    Err(error) => {
                        Some(Reply { binding, identity }.not_released(Answer::of_read(&error)))
                    }
                };
            }
            None => {}
        }
        // The consent the request was accepted with. It is the record's,
        // whatever this call presents: a confirmation is not part of what
        // identifies a request, and one that was accepted is the
        // request's for as long as its record stands, however old it is.
        let consent = match record.confirmation.map(|id| self.confirmation_record(id)) {
            Some(Ok(consent)) => consent,
            Some(Err(error)) => {
                let ran = Ran {
                    answer: Answer::of_read(&error),
                    standing: Standing::Stopped { journal: None },
                };
                return Some(self.settled(&Reply { binding, identity }, &accepted, ran));
            }
            None => None,
        };
        let call = self.call_context(consent.as_ref(), session);
        // A binding that needs confirmation (its command's answer, but for
        // the factory's close, whose consent is the operator's standing one)
        // is entered again by the one function that compares what is there
        // with what was previewed, whatever its binding's own `reenter` is. A
        // binding of such a command that does not give its probes is not run.
        let entered = if binding.needs_confirmation() {
            match binding.as_confirmed() {
                Some(confirmed) => confirm::reenter(confirmed, &call, &accepted, journal),
                None => Err(Ran {
                    answer: Answer::stopped(ResultCode::InternalError),
                    standing: Standing::Stopped { journal: None },
                }),
            }
        } else {
            binding.reenter(&call, &accepted, journal)
        };
        let reply = Reply { binding, identity };
        Some(match entered {
            Ok(entered) => self.called(&reply, &accepted, session, || {
                binding.rerun(&call, &accepted, &entered)
            }),
            Err(ran) => self.settled(&reply, &accepted, ran),
        })
    }
}

#[cfg(test)]
#[path = "reenter_tests.rs"]
mod tests;
