//! A repository's pending setup, as `repo list` and `repo inspect` report it.

use rusqlite::{Connection, OptionalExtension};

use super::{ProblemDto, PullRequestDto, ReadError, RepositorySetupDto};
use crate::{
    canonical, forge,
    repository::setup::record::{self, SetupRecord, SetupState},
    results::{ProblemCode, ResultCode},
};

/// `read_pending_setup`, for a read that must answer whatever the record
/// holds: a record this build cannot read (`recovery_required`, or the
/// internal error a corrupt row converts to) reads as no setup, with the
/// `setup_unreadable` problem for the caller to report. A busy or
/// unavailable index still refuses.
pub(super) fn read_setup_or_problem(
    connection: &Connection,
    repository_id: i64,
    is_complete: impl FnOnce(&SetupRecord) -> bool,
    fetch_url: impl FnOnce(&str) -> Option<String>,
) -> Result<(Option<RepositorySetupDto>, Option<ProblemDto>), ReadError> {
    match read_pending_setup(connection, repository_id, is_complete, fetch_url) {
        Ok(setup) => Ok((setup, None)),
        Err(error)
            if matches!(
                error.code(),
                ResultCode::RecoveryRequired | ResultCode::InternalError
            ) =>
        {
            Ok((
                None,
                Some(ProblemDto {
                    code: ProblemCode::SetupUnreadable,
                    path: None,
                    target_id: None,
                    reason: None,
                }),
            ))
        }
        Err(error) => Err(error),
    }
}

/// The primary branch the root checkout is read against (design Part F,
/// R-17), for a registration with a reason to expect polls: the registry
/// knows a publication remote, which a poll keeps when the working tree's
/// configuration cannot be read, or a setup is pending, whose record names
/// the primary and the remote. It is never read from the checked-out
/// branch's configuration file, which a root on another branch may lack. A
/// registration with neither reads as none, as does one whose rows cannot
/// be read: this verb answers whatever is wrong.
pub(super) fn checkout_primary(
    connection: &Connection,
    repository_id: i64,
    setup_pending: bool,
) -> Option<String> {
    let known = connection
        .query_row(
            "SELECT known_remote_name, known_primary_branch
               FROM remote_polling_state WHERE repository_id = ?1",
            [repository_id],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, Option<String>>(1)?,
                ))
            },
        )
        .ok()
        .and_then(|(remote, primary)| remote.and(primary));
    known.or_else(|| {
        if !setup_pending {
            return None;
        }
        record::read(connection, repository_id)
            .ok()
            .flatten()
            .map(|record| record.primary_branch)
    })
}

/// The setup of the registration `repository_id`, if it has one.
///
/// A record the caller finds `is_complete` reads as none: the local primary
/// already holds it. `repo list` reads the index only and cannot tell, so it
/// reports every record (design K-16). `fetch_url` is the setup remote's
/// fetch URL when the caller has it: `repo list` has none, so the link of a
/// forge whose address needs the URL has a null `url`.
pub(super) fn read_pending_setup(
    connection: &Connection,
    repository_id: i64,
    is_complete: impl FnOnce(&SetupRecord) -> bool,
    fetch_url: impl FnOnce(&str) -> Option<String>,
) -> Result<Option<RepositorySetupDto>, ReadError> {
    let Some(record) = record::read(connection, repository_id)? else {
        return Ok(None);
    };
    let url = fetch_url(&record.remote_name);
    // Built first: a record whose configuration cannot be read is reported
    // as unreadable whether or not the primary holds it.
    let setup = setup_dto(&record, url.as_deref())?;
    Ok((!is_complete(&record)).then_some(setup))
}

/// The setup's object. The link is built here, when read, from the record's
/// intended configuration and the remote's fetch URL; the record holds no
/// URL. A configuration that cannot be read is `recovery_required`.
fn setup_dto(
    record: &SetupRecord,
    fetch_url: Option<&str>,
) -> Result<RepositorySetupDto, ReadError> {
    let configuration = intended_configuration(record)?;
    let branch = format!("manyhands/setup/{}", record.setup_id);
    let forge = forge::recognise(fetch_url, configuration.forge().as_ref());
    let link = forge::pull_request_link(forge.as_ref(), &branch, &record.primary_branch);
    Ok(dto_of(record, &configuration, record.state(), &link))
}

/// The record's intended configuration; one that cannot be read is
/// `recovery_required`.
fn intended_configuration(record: &SetupRecord) -> Result<canonical::RepositoryConfig, ReadError> {
    std::str::from_utf8(&record.configuration)
        .ok()
        .and_then(|text| canonical::parse_repository_config(text).ok())
        .ok_or_else(|| ReadError::new(ResultCode::RecoveryRequired))
}

fn dto_of(
    record: &SetupRecord,
    configuration: &canonical::RepositoryConfig,
    state: SetupState,
    link: &forge::PullRequestLink,
) -> RepositorySetupDto {
    RepositorySetupDto {
        id: record.setup_id.to_string(),
        kind: record.kind.as_str().to_owned(),
        state: state.as_str().to_owned(),
        request_id: record.request_id.to_string(),
        branch: format!("manyhands/setup/{}", record.setup_id),
        remote: record.remote_name.clone(),
        integration: configuration.integration().as_str().to_owned(),
        pull_request: PullRequestDto::from(link),
    }
}

/// The setup a mutation answers with: the record, in `state`, with `link`
/// as the pull request.
pub(crate) fn setup_of(
    record: &SetupRecord,
    state: SetupState,
    link: &forge::PullRequestLink,
) -> Result<RepositorySetupDto, ReadError> {
    Ok(dto_of(
        record,
        &intended_configuration(record)?,
        state,
        link,
    ))
}

/// The setup a mutation answers with, with the link built from the remote's
/// fetch URL as a read builds it.
pub(crate) fn setup_with_url(
    record: &SetupRecord,
    fetch_url: Option<&str>,
) -> Result<RepositorySetupDto, ReadError> {
    setup_dto(record, fetch_url)
}

/// Whether the registration's stored configuration blob already shows the
/// setup `record` complete, for `repo list`, which reads the index only
/// (design K-16): a first-time setup once the registration has a blob, a
/// change once it has one that is not the blob the change began from. The
/// column is written by the primary's observation, so this lags until the
/// next index refresh; a blob that cannot be read shows nothing.
pub(super) fn index_shows_complete(
    connection: &Connection,
    repository_id: i64,
    record: &SetupRecord,
) -> bool {
    let stored: Option<String> = connection
        .query_row(
            "SELECT config_blob_oid FROM repositories WHERE id = ?1",
            [repository_id],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .flatten();
    let Some(blob) = stored.and_then(|text| git2::Oid::from_str(&text).ok()) else {
        return false;
    };
    record.base_configuration_oid != Some(blob)
}
