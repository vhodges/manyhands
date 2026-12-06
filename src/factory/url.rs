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
        Some(RepositoryUrl(
            match location.port.filter(|port| *port != 22) {
                Some(port) => format!("{}:{port}/{}", location.host, location.path),
                None => format!("{}/{}", location.host, location.path),
            },
        ))
    }

    /// A URL read back from its own text, as [`RepositoryUrl::as_str`] gave it
    /// to a store.
    pub(super) fn from_normalised(text: String) -> RepositoryUrl {
        debug_assert!(
            RepositoryUrl::parse(&format!("ssh://{text}")).is_some_and(|url| url.0 == text),
            "{text:?} is not a normalised repository URL"
        );
        RepositoryUrl(text)
    }

    /// The text `host[:port]/path`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
