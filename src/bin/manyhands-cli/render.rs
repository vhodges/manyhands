use std::io::{self, Write};

use crate::human_admin;
use manyhands::results::{Envelope, FailureClass, RecoveryAction, RecoveryActionKind, ResultCode};
use manyhands::{
    repository::{ItemDtoKind, MutationDataDto, PrepareDataDto},
    results::Outcome,
};
use serde::Serialize;

pub fn mutation_output(
    json: bool,
    envelope: &Envelope<MutationDataDto>,
    passphrase_supplied: bool,
) -> Output {
    if json {
        return json_output(envelope);
    }
    if envelope.failure_class().is_some() {
        return human_failure(
            envelope,
            Some(&human_admin::failure_extra(envelope, passphrase_supplied)),
        );
    }
    let human = human_admin::mutation_success(envelope);
    Output {
        stdout: human.stdout.into_bytes(),
        stderr: Vec::new(),
        status: exit_status(envelope.failure_class()),
    }
}
pub fn prepare_output(json: bool, envelope: &Envelope<PrepareDataDto>) -> Output {
    if json {
        return json_output(envelope);
    }
    if envelope.failure_class().is_some() {
        let extra = envelope.data.as_ref().map(human_admin::fields);
        return human_failure(envelope, extra.as_deref());
    }
    let mut notes = Vec::new();
    let stdout = match envelope.data.as_ref() {
        Some(PrepareDataDto::Preview(preview)) => format!(
            "{}Apply with the same command and --confirm {}; add --request-id unless you run it at a terminal.\n",
            human_admin::preview(preview),
            field(&preview.confirmation_id)
        ),
        _ if envelope.outcome == Outcome::Noop => {
            let mut text = "Already applied; nothing changed.\n".to_owned();
            // The no-op preview of `item republish` says to run `item sync`.
            if let Some(more) = human_admin::republish_noop(envelope) {
                text.push_str(&more.stdout);
                notes = more.notes;
            }
            text
        }
        _ => format!("{}\n", field(&envelope.message)),
    };
    Output {
        stdout: stdout.into_bytes(),
        stderr: note_lines(&notes).into_bytes(),
        status: exit_status(envelope.failure_class()),
    }
}

pub fn observation_output(
    json: bool,
    envelope: &Envelope<manyhands::repository::HostObservationDto>,
    supplied: bool,
) -> Output {
    if !json && envelope.failure_class().is_some() {
        return human_failure(
            envelope,
            (supplied && envelope.code == ResultCode::TransportUnavailable)
                .then_some("hint: if the passphrase was wrong, run the command again"),
        );
    }
    envelope_output(json, envelope, human_admin::observation)
}

pub const USAGE_CODE: ResultCode = ResultCode::UsageError;
pub const UNAVAILABLE_CODE: ResultCode = ResultCode::CommandUnavailable;

pub struct Human {
    pub stdout: String,
    pub notes: Vec<String>,
}

pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub status: i32,
}

pub fn exit_status(class: Option<FailureClass>) -> i32 {
    match class {
        None => 0,
        Some(FailureClass::Input) => 2,
        Some(FailureClass::Blocked) => 3,
        Some(FailureClass::Incomplete) => 4,
        Some(FailureClass::Transient) => 5,
        Some(FailureClass::Internal) => 1,
        Some(FailureClass::Cancelled) => 130,
    }
}

pub fn envelope_output<T: Serialize>(
    json: bool,
    envelope: &Envelope<T>,
    human: impl FnOnce(&T) -> Human,
) -> Output {
    if json {
        return json_output(envelope);
    }
    if envelope.failure_class().is_some() {
        return human_failure(envelope, None);
    }
    let rendered = envelope.data.as_ref().map(human).unwrap_or(Human {
        stdout: String::new(),
        notes: Vec::new(),
    });
    Output {
        stdout: rendered.stdout.into_bytes(),
        stderr: note_lines(&rendered.notes).into_bytes(),
        status: exit_status(envelope.failure_class()),
    }
}

pub fn failure_output(
    json: bool,
    envelope: &Envelope<serde_json::Value>,
    extra: Option<String>,
) -> Output {
    if json {
        json_output(envelope)
    } else {
        human_failure(envelope, extra.as_deref())
    }
}

fn json_output<T: Serialize>(envelope: &Envelope<T>) -> Output {
    match serde_json::to_string(envelope) {
        Ok(text) => Output {
            stdout: format!("{text}\n").into_bytes(),
            stderr: Vec::new(),
            status: exit_status(envelope.failure_class()),
        },
        Err(_) => {
            // Serialize only the fixed public failure, never the backend error.
            let failure = Envelope::<serde_json::Value>::failure(
                &envelope.command,
                envelope.scope.clone(),
                ResultCode::InternalError,
                Vec::new(),
            );
            json_output(&failure)
        }
    }
}

/// A result's human output in the compact form C4's and C5's verbs share:
/// C2's lines of `shown`, the envelope with any data `body` shows left out,
/// then `body`. A success prints both on stdout. A failure prints them on
/// stderr, then `after`, then the `next:` lines of `recovery`, the actions no
/// line of `body` or `after` renders. `notes` follow on stderr either way.
pub fn compact(
    shown: &Envelope<MutationDataDto>,
    supplied: bool,
    body: &str,
    after: &str,
    recovery: Vec<RecoveryAction>,
    notes: &str,
) -> Output {
    if shown.failure_class().is_none() {
        let mut stdout = human_admin::mutation_success(shown).stdout;
        stdout.push_str(body);
        return Output {
            stdout: stdout.into_bytes(),
            stderr: notes.as_bytes().to_vec(),
            status: exit_status(None),
        };
    }
    let mut extra = human_admin::failure_extra(shown, supplied);
    extra.push_str(body);
    extra.push_str(after);
    let mut output = failure_output(false, &refusal_of(shown, recovery), Some(extra));
    output.stderr.extend(notes.as_bytes());
    output
}

/// A refusal's lines without its data, which the caller has shown.
pub fn refusal_of<T>(
    envelope: &Envelope<T>,
    recovery: Vec<RecoveryAction>,
) -> Envelope<serde_json::Value> {
    Envelope {
        schema_version: envelope.schema_version,
        command: envelope.command.clone(),
        request_id: envelope.request_id.clone(),
        operation_id: envelope.operation_id.clone(),
        outcome: envelope.outcome,
        code: envelope.code,
        message: envelope.message.clone(),
        scope: envelope.scope.clone(),
        effects: envelope.effects.clone(),
        data: None,
        recovery,
    }
}

/// What a missing context's note says, here and in `context observe-local`.
pub const NO_CONTEXT_NOTE: &str = "this item has no editing context, and a save makes one; <new-request-id> is a placeholder to fill in, and the save's --input - takes {\"observation\": \"...\"}, with the observation ticket show or document show prints, and the fields it changes, such as \"body\".";

/// The save that makes an item's editing context, as a pasteable command.
pub fn save_line(kind: ItemDtoKind, root: &str, item: &str) -> String {
    let save = match kind {
        ItemDtoKind::Document => "document save",
        ItemDtoKind::Ticket => "ticket save",
    };
    format!(
        "manyhands-cli {save} --repo {} --id {} --input - --request-id <new-request-id>",
        quoted(root),
        field(item)
    )
}

/// `note` as one `note:` line, ended.
pub fn note_line(note: &str) -> String {
    format!("note: {note}\n")
}

/// `notes` as `note:` lines, each ended.
pub fn note_lines(notes: &[String]) -> String {
    notes.iter().map(|note| format!("note: {note}\n")).collect()
}

/// A root in a `next:` command: single-quoted for a POSIX shell, with
/// controls escaped as C3's `path observe` escapes a path, and each single
/// quote closed, escaped and opened again.
pub fn quoted(root: &str) -> String {
    format!("'{}'", field(root).replace('\'', r"'\''"))
}

/// Escape only field-owned controls, preserving ordinary Unicode and paths.
/// Never apply this to layout, canonical public-key text or requested bodies/sources.
pub(super) fn field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control() {
            escaped.extend(character.escape_default());
        } else {
            escaped.push(character);
        }
    }
    escaped
}

/// `field`, and also the Unicode format characters (category Cf: tag
/// characters, zero-width and bidirectional controls, the soft hyphen, the
/// byte order mark), escaped as `\u{..}`. They are not controls, yet they
/// hide text from an operator who reads a diff or a prompt to approve it, so
/// the renderers of definition content use this and not `field`.
pub(super) fn definition_field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control() || is_format(character) {
            escaped.extend(character.escape_default());
        } else {
            escaped.push(character);
        }
    }
    escaped
}

/// Whether `character` is in Unicode's general category Cf.
fn is_format(character: char) -> bool {
    matches!(
        u32::from(character),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// The hint that says to send a request again, as its own command line
/// cannot be named here.
pub fn resend_hint(request: &str) -> String {
    format!(
        "hint: send request {} again with its original command and input\n",
        field(request)
    )
}

/// The line a recovery action is printed as. `request.retry` means "send the
/// same command again with the same `--request-id`", which no command line
/// says, so it is a hint. For a `busy` result the actions that name what
/// holds the reservation are runnable `manyhands-cli` commands, when the
/// result names its repository. Any other action is printed as it is.
pub fn action_line(action: &RecoveryAction, root: Option<&str>, runnable: bool) -> String {
    if action.action == RecoveryActionKind::RequestRetry
        && let Some(request) = action.arguments.get("request_id").and_then(|v| v.as_str())
    {
        return resend_hint(request);
    }
    // The conflict's actions are runnable commands wherever they are offered:
    // the way on from a pending conflict is the same whatever it refused.
    if runnable
        || matches!(
            action.action,
            RecoveryActionKind::ConflictShow | RecoveryActionKind::ConflictAbandon
        )
    {
        let request = action.arguments.get("request_id").and_then(|v| v.as_str());
        let mut cancel_then_resend = None;
        let command = match (action.action, action.operation_id.as_deref(), request) {
            (RecoveryActionKind::RequestCancel, _, Some(request)) => {
                cancel_then_resend = Some(request);
                Some(format!("request cancel --request-id {}", field(request)))
            }
            (RecoveryActionKind::OperationShow, Some(operation), _) if root.is_some() => {
                Some(format!(
                    "operation show --repo {} --operation-id {}",
                    quoted(root.unwrap_or_default()),
                    field(operation)
                ))
            }
            (RecoveryActionKind::ConflictShow, Some(operation), _) if root.is_some() => {
                Some(format!(
                    "conflict show --repo {} --operation-id {}",
                    quoted(root.unwrap_or_default()),
                    field(operation)
                ))
            }
            (RecoveryActionKind::ConflictAbandon, Some(operation), _) if root.is_some() => {
                Some(format!(
                    "conflict abandon --repo {} --operation-id {} --prepare",
                    quoted(root.unwrap_or_default()),
                    field(operation)
                ))
            }
            (RecoveryActionKind::OperationResume, Some(operation), _) if root.is_some() => {
                Some(format!(
                    "operation resume --repo {} --operation-id {}",
                    quoted(root.unwrap_or_default()),
                    field(operation)
                ))
            }
            _ => None,
        };
        if let Some(command) = command {
            let mut line = format!("next: manyhands-cli {command}\n");
            // A cancelled holder keeps the reservation until it is sent
            // again, so the line to cancel it says so.
            if let Some(holder) = cancel_then_resend {
                line.push_str(&format!(
                    "hint: after it, send request {} again with its original command and input, which ends it cancelled and releases the reservation\n",
                    field(holder)
                ));
            }
            return line;
        }
    }
    let mut line = format!("next: {}", action.action.as_str());
    for (key, value) in &action.arguments {
        line.push_str(&format!(" {key}="));
        match value.as_str() {
            Some(text) => line.push_str(&field(text)),
            None => line.push_str(&value.to_string()),
        }
    }
    line.push('\n');
    line
}

fn human_failure<T>(envelope: &Envelope<T>, extra: Option<&str>) -> Output {
    let mut stderr = format!(
        "error: {}\ncode: {}\n",
        envelope.message,
        envelope.code.as_str()
    );
    if let Some(extra) = extra {
        stderr.push_str(extra.trim_end_matches('\n'));
        stderr.push('\n');
    }
    for recovery in &envelope.recovery {
        stderr.push_str(&action_line(
            recovery,
            envelope.scope.repository.as_deref(),
            envelope.code == ResultCode::Busy,
        ));
    }
    Output {
        stdout: Vec::new(),
        stderr: stderr.into_bytes(),
        status: exit_status(envelope.failure_class()),
    }
}

fn write_output(
    output: &Output,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> io::Result<()> {
    stdout.write_all(&output.stdout)?;
    stdout.flush()?;
    stderr.write_all(&output.stderr)?;
    stderr.flush()
}

pub fn write_and_exit(output: Output) -> ! {
    let status = match write_output(&output, &mut io::stdout().lock(), &mut io::stderr().lock()) {
        Ok(()) => output.status,
        Err(_) => 1,
    };
    std::process::exit(status)
}

/// Helpers the CLI's unit tests share for reading an `Output`. They live
/// here because `tests/cli_remote.rs` mounts `render.rs` and `human_admin.rs`
/// (and so `human_admin_tests.rs`) but no other module.
#[cfg(test)]
pub mod test_support {
    use super::Output;

    pub fn stdout(output: &Output) -> &str {
        std::str::from_utf8(&output.stdout).unwrap()
    }

    pub fn stderr(output: &Output) -> &str {
        std::str::from_utf8(&output.stderr).unwrap()
    }

    /// No byte of `text` is a control other than a line's end.
    pub fn no_raw_control(text: &str) {
        assert!(
            !text.chars().any(|c| c.is_control() && c != '\n'),
            "{text:?}"
        );
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
