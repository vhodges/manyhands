use crate::{
    catalog::{CommandSpec, Kind},
    human_admin,
    progress::HumanProgress,
    prompt::{self, Asked, Consent, TerminalProvider},
    render::{self, Output},
    terminal::Terminal,
};
use manyhands::{
    repository::{keys::SessionCredentials, *},
    results::{Envelope, Outcome, RecoveryActionKind, ResultCode, Scope},
};
use std::{cell::Cell, io::Write, time::Duration};

#[derive(Debug, PartialEq, Eq)]
pub enum Flow {
    Prepare,
    Execute {
        confirmation: Option<ConfirmationId>,
    },
    Interactive,
}
pub fn flow(
    prepare: bool,
    confirm: Option<ConfirmationId>,
    confirmed: bool,
    interactive: bool,
    record_exists: bool,
) -> Flow {
    if prepare {
        Flow::Prepare
    } else if confirm.is_some() || !confirmed || !interactive || record_exists {
        Flow::Execute {
            confirmation: confirm,
        }
    } else {
        Flow::Interactive
    }
}
pub trait Boundary {
    fn prepare(&self, mutation: &Mutation) -> Envelope<PrepareDataDto>;
    fn execute(
        &self,
        call: MutationCall,
        credentials: &mut SessionCredentials<TerminalProvider<'_>>,
        progress: &mut dyn ProgressSink,
    ) -> Envelope<MutationDataDto>;
    fn request_exists(&self, id: RequestId) -> Result<bool, Envelope<RequestDto>>;
}
/// Whether a Ctrl-C stops the mutation at its next safe point (R-21): the
/// verbs that stop at safe points or take a synchronization up. Their
/// `execute` runs inside the Ctrl-C window.
pub fn stops_on_ctrl_c(mutation: &Mutation) -> bool {
    matches!(
        mutation,
        Mutation::ItemSync(_)
            | Mutation::RepoSync(_)
            | Mutation::ItemRepublish(_)
            | Mutation::CommentAdd(_)
            | Mutation::ConflictResolve(_)
            | Mutation::OperationResume(_)
            | Mutation::DocumentPromote(_)
            | Mutation::TicketClose(_)
            | Mutation::TicketWithdrawClosure(_)
            | Mutation::PollOnce(_)
            | Mutation::PollOnceRetiring(_)
            | Mutation::ContextRetire(_)
            | Mutation::ContextCleanup(_)
            | Mutation::LocalContextSync(_)
            | Mutation::LocalContextResolve(_)
    )
}
impl Boundary for RepositoryService {
    fn prepare(&self, mutation: &Mutation) -> Envelope<PrepareDataDto> {
        RepositoryService::prepare(self, mutation)
    }
    fn execute(
        &self,
        call: MutationCall,
        credentials: &mut SessionCredentials<TerminalProvider<'_>>,
        progress: &mut dyn ProgressSink,
    ) -> Envelope<MutationDataDto> {
        if stops_on_ctrl_c(&call.mutation) {
            crate::interrupt::during(|token| {
                RepositoryService::execute(self, call, credentials, progress, token)
            })
        } else {
            RepositoryService::execute(self, call, credentials, progress, &CancellationToken::new())
        }
    }
    fn request_exists(&self, id: RequestId) -> Result<bool, Envelope<RequestDto>> {
        let envelope = self.show_request(id);
        if envelope.failure_class().is_none() {
            Ok(true)
        } else if envelope.code == ResultCode::RequestNotFound {
            Ok(false)
        } else {
            Err(envelope)
        }
    }
}
pub const RETRY_DELAYS_MS: [u64; 3] = [100, 200, 400];
pub fn should_retry(envelope: &Envelope<MutationDataDto>, request_id: RequestId) -> bool {
    // What a lifecycle answer names as blocking won't pass by itself.
    // A degraded index stays so until it is rebuilt, whether or not the
    // reason has the command's own data beside it.
    let degraded = matches!(
        &envelope.data,
        Some(MutationDataDto::Busy(data)) if data.reason == BusyReason::IndexUnavailable
    );
    let names_blockers = degraded
        || match envelope.data.as_ref().map(MutationDataDto::command_data) {
            Some(MutationDataDto::Lifecycle(data)) => !data.blockers.is_empty(),
            // A branch record's data names what stands in the way as a
            // lifecycle's does.
            Some(MutationDataDto::PullRequestClosure(data)) => !data.blockers.is_empty(),
            // So does a pull-request promote's.
            Some(MutationDataDto::PullRequestPromotion(data)) => !data.blockers.is_empty(),
            _ => false,
        };
    if names_blockers {
        return false;
    }
    (envelope.code == ResultCode::Busy || envelope.outcome == Outcome::Partial)
        && envelope.recovery.first().is_some_and(|action| {
            action.action == RecoveryActionKind::RequestRetry
                && action
                    .arguments
                    .get("request_id")
                    .and_then(serde_json::Value::as_str)
                    == Some(request_id.to_string().as_str())
        })
}
pub struct Session {
    pub json: bool,
    pub interactive: bool,
    pub terminal: Option<Box<dyn Terminal>>,
}
pub struct MutationFlags {
    pub request_id: Option<RequestId>,
    pub allocated: bool,
    pub prepare: bool,
    pub confirm: Option<ConfirmationId>,
}
impl MutationFlags {
    // Shared with argument validation: the note must precede input, store
    // lookup and prompts, and subsequent CLI refusals retain this exact ID.
    pub fn allocate(&mut self, session: &Session) {
        if !self.prepare && self.request_id.is_none() && session.interactive {
            let id = RequestId::new();
            note(&format!("request: {id}"));
            self.request_id = Some(id);
            self.allocated = true;
        }
    }
}
#[derive(Default)]
pub struct Extras {
    pub identity: Option<CommitIdentity>,
}
pub struct Plan {
    pub identity_prompt: bool,
    pub retry: bool,
}
/// C2's bounded retry, with no identity prompt: what most verbs run.
pub const RETRYING: Plan = Plan {
    identity_prompt: false,
    retry: true,
};
pub fn note(line: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

pub fn run(
    boundary: &dyn Boundary,
    session: &mut Session,
    spec: &'static CommandSpec,
    flags: MutationFlags,
    plan: Plan,
    build: &mut dyn FnMut(&Extras) -> Mutation,
    sleep: &mut dyn FnMut(Duration),
) -> Output {
    finish(
        session.json,
        drive(boundary, session, spec, flags, plan, build, sleep),
        |envelope| render::prepare_output(false, envelope),
        |envelope, supplied| render::mutation_output(false, envelope, supplied),
    )
}

/// The tail a verb's `drive` shares: an answer as it is, JSON as C2 renders
/// it, and in human mode a prepare by `prepared` and a result by `executed`.
pub fn finish(
    json: bool,
    driven: Driven,
    prepared: impl FnOnce(&Envelope<PrepareDataDto>) -> Output,
    executed: impl FnOnce(&Envelope<MutationDataDto>, bool) -> Output,
) -> Output {
    match driven {
        Driven::Answered(output) => output,
        Driven::Prepared(envelope) if json => render::prepare_output(true, &envelope),
        Driven::Prepared(envelope) => prepared(&envelope),
        Driven::Executed { envelope, supplied } if json => {
            render::mutation_output(true, &envelope, supplied)
        }
        Driven::Executed { envelope, supplied } => match apart(&envelope) {
            // A `busy` held back by a lock, with the command's own data
            // beside the reason: the verb shows its data as it always
            // does, and the lock follows.
            Some((shown, reason)) => {
                let mut output = executed(&shown, supplied);
                output
                    .stderr
                    .extend(human_admin::busy_lines(reason).into_bytes());
                output
            }
            None => executed(&envelope, supplied),
        },
    }
}

/// `envelope` with the command's own data in the place of a busy answer's
/// data, and the reason that data was given beside; `None` when the data is
/// not that, or is the reason alone.
fn apart(envelope: &Envelope<MutationDataDto>) -> Option<(Envelope<MutationDataDto>, BusyReason)> {
    let Some(MutationDataDto::Busy(BusyDto {
        reason,
        data: Some(inner),
    })) = &envelope.data
    else {
        return None;
    };
    let mut shown = envelope.clone();
    shown.data = Some((**inner).clone());
    Some((shown, *reason))
}

/// What a run came to: an answer the CLI gave without executing, or the
/// envelope of the last `execute`, for the verb to render.
pub enum Driven {
    Answered(Output),
    /// The answer of a prepare, for the verb to render.
    Prepared(Box<Envelope<PrepareDataDto>>),
    Executed {
        envelope: Box<Envelope<MutationDataDto>>,
        /// Whether a passphrase was supplied during the run.
        supplied: bool,
    },
}

/// `run`, with the last envelope given back unrendered.
pub fn drive(
    boundary: &dyn Boundary,
    session: &mut Session,
    spec: &'static CommandSpec,
    mut flags: MutationFlags,
    plan: Plan,
    build: &mut dyn FnMut(&Extras) -> Mutation,
    sleep: &mut dyn FnMut(Duration),
) -> Driven {
    // A run starts with no Ctrl-C latched (R-36).
    crate::interrupt::reset();
    let command = format!("{} {}", spec.resource, spec.verb);
    let confirmed = matches!(
        spec.kind,
        Kind::Mutation {
            confirmed: true,
            ..
        }
    );
    let mut extras = Extras::default();
    if flags.prepare {
        return Driven::Prepared(Box::new(boundary.prepare(&build(&extras))));
    }
    flags.allocate(session);
    let request_id = match flags.request_id {
        Some(id) => id,
        None => {
            return Driven::Answered(refusal(
                session,
                &command,
                None,
                ResultCode::UsageError,
                None,
            ));
        }
    };
    let exists = if confirmed
        && session.interactive
        && flags.request_id.is_some()
        && !flags.allocated
        && flags.confirm.is_none()
    {
        match boundary.request_exists(request_id) {
            Ok(exists) => exists,
            Err(envelope) => {
                return Driven::Answered(render::envelope_output(
                    session.json,
                    &envelope,
                    human_admin::request,
                ));
            }
        }
    } else {
        false
    };
    let confirmation = match flow(false, flags.confirm, confirmed, session.interactive, exists) {
        Flow::Prepare => unreachable!("prepare returned before allocating a request"),
        Flow::Execute { confirmation } => confirmation,
        Flow::Interactive => {
            let mut envelope = boundary.prepare(&build(&extras));
            if envelope.code == ResultCode::IdentityRequired && plan.identity_prompt {
                let asked = match session.terminal.as_deref_mut() {
                    Some(terminal) => prompt::identity(terminal),
                    None => Asked::Cancelled,
                };
                match asked {
                    Asked::Answer(identity) => extras.identity = Some(identity),
                    Asked::Cancelled => {
                        return Driven::Answered(refusal(
                            session,
                            &command,
                            Some(request_id),
                            ResultCode::Cancelled,
                            None,
                        ));
                    }
                    Asked::Exhausted => {
                        return Driven::Answered(refusal(
                            session,
                            &command,
                            Some(request_id),
                            ResultCode::InvalidInput,
                            None,
                        ));
                    }
                }
                note(&identity_note(request_id));
                envelope = boundary.prepare(&build(&extras));
            }
            let Some(preview) = envelope.data.as_ref().and_then(PrepareDataDto::preview) else {
                return Driven::Prepared(Box::new(envelope));
            };
            let consent = session
                .terminal
                .as_deref_mut()
                .map(|t| prompt::consent(t, &human_admin::preview(preview)))
                .unwrap_or(Consent::No);
            if matches!(consent, Consent::No) {
                return Driven::Answered(refusal(
                    session,
                    &command,
                    Some(request_id),
                    ResultCode::Cancelled,
                    None,
                ));
            }
            // A library preview always contains a canonical confirmation ID.
            match ConfirmationId::parse(&preview.confirmation_id) {
                Ok(id) => Some(id),
                Err(_) => {
                    return Driven::Answered(refusal(
                        session,
                        &command,
                        Some(request_id),
                        ResultCode::InternalError,
                        None,
                    ));
                }
            }
        }
    };
    let supplied = Cell::new(false);
    let terminal = if session.interactive {
        session
            .terminal
            .as_deref_mut()
            .map(|t| t as &mut dyn Terminal)
    } else {
        None
    };
    let mut credentials = SessionCredentials::new(TerminalProvider::new(terminal, &supplied));
    let mut human_progress = HumanProgress::default();
    let mut no_progress = NoProgress;
    let progress: &mut dyn ProgressSink = if session.json {
        &mut no_progress
    } else {
        &mut human_progress
    };
    let mut attempts = 0;
    loop {
        let envelope = boundary.execute(
            MutationCall {
                request_id,
                confirmation,
                mutation: build(&extras),
            },
            &mut credentials,
            progress,
        );
        // No retry follows a Ctrl-C latched in this run (R-36), wherever
        // in the call it landed.
        if !plan.retry
            || attempts == RETRY_DELAYS_MS.len()
            || !should_retry(&envelope, request_id)
            || crate::interrupt::latched()
        {
            return Driven::Executed {
                envelope: Box::new(envelope),
                supplied: supplied.get(),
            };
        }
        if !session.json {
            note("progress: retrying");
        }
        sleep(Duration::from_millis(RETRY_DELAYS_MS[attempts]));
        attempts += 1;
    }
}

fn identity_note(id: RequestId) -> String {
    format!(
        "note: request {id} now includes the identity you entered; every retry, including at a terminal, must give it as \"identity\" in --input"
    )
}

pub fn refusal(
    session: &Session,
    command: &str,
    request_id: Option<RequestId>,
    code: ResultCode,
    detail: Option<String>,
) -> Output {
    let mut envelope = Envelope::classified_mutation(
        command,
        Scope::default(),
        code == ResultCode::Cancelled,
        code,
        manyhands::results::Effects::not_requested(),
        false,
    );
    envelope.request_id = request_id.map(|id| id.to_string());
    let mut extra = String::new();
    if let Some(id) = &envelope.request_id {
        extra.push_str(&format!("request: {id}\n"));
    }
    if let Some(detail) = detail {
        extra.push_str(&detail);
        extra.push('\n');
    }
    render::failure_output(
        session.json,
        &envelope,
        (!extra.is_empty()).then_some(extra),
    )
}

#[cfg(test)]
#[path = "mutate_tests.rs"]
mod tests;
