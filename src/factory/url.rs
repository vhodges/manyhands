//! A repository's URL as governance compares it.

/// A repository URL, normalised: `host[:port]/path`.
///
/// Built on [`crate::forge::parse`] (the user is dropped, the host
/// lowercased, slashes and one `.git` trimmed, the path's case kept) with one
/// more step, which the link parser does not take: a port of 22 is dropped,
/// so `ssh://h:22/x` and `h:x` are one repository.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RepositoryUrl(String);

impl RepositoryUrl {
    /// The normalised URL, or `None` for any form that is not
    /// `ssh://[user@]host[:port]/path` or `[user@]host:path`.
    pub fn parse(text: &str) -> Option<RepositoryUrl> {
        if text.chars().any(char::is_control) {
            return None;
        }
        let location = crate::forge::parse(text)?;
        // A single letter before the colon is a Windows drive (`C:\x\hub`,
        // `C:/x/hub`), a path and not the scp form of a host.
        let scheme = text
            .get(..6)
            .is_some_and(|start| start.eq_ignore_ascii_case("ssh://"));
        if !scheme && location.host.len() == 1 && location.host.is_ascii() {
            return None;
        }
        Some(RepositoryUrl(
            match location.port.filter(|port| *port != 22) {
                Some(port) => format!("{}:{port}/{}", location.host, location.path),
                None => format!("{}/{}", location.host, location.path),
            },
        ))
    }

    /// A URL read back from its own text, as [`RepositoryUrl::as_str`] gave it
    /// to a store, or `None` when the text is not of the form `host[:port]/path`
    /// (a host without whitespace, a slash, a path, and no control character
    /// anywhere: what `parse` can produce, whose path may hold spaces). The
    /// text is not parsed again: normalising is not idempotent (`h:a.git.git`
    /// gives `h/a.git`, which parses to `h/a`).
    pub(super) fn from_normalised(text: &str) -> Option<RepositoryUrl> {
        let (host, path) = text.split_once('/')?;
        let well_formed = !host.is_empty()
            && !path.is_empty()
            && !host.chars().any(char::is_whitespace)
            && !text.chars().any(char::is_control);
        well_formed.then(|| RepositoryUrl(text.to_owned()))
    }

    /// The text `host[:port]/path`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
