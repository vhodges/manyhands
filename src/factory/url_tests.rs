use super::RepositoryUrl;

/// Both URL forms and their variants: the text each normalises to, or
/// `None` for a form `serves` does not take.
#[test]
fn both_forms_normalise_alike() {
    let rows: [(&str, Option<&str>); 16] = [
        ("ssh://git@Host:22/org/repo.git/", Some("host/org/repo")),
        ("ssh://Host/org/repo", Some("host/org/repo")),
        ("git@host:org/repo.git", Some("host/org/repo")),
        ("host:org/repo", Some("host/org/repo")),
        ("ssh://host:2222/org/repo", Some("host:2222/org/repo")),
        ("ssh://host/Org/Repo", Some("host/Org/Repo")),
        ("SSH://HOST/org/repo/", Some("host/org/repo")),
        ("https://host/org/repo", None),
        ("file:///x", None),
        ("/srv/x", None),
        ("host:", None),
        ("ssh://host/", None),
        ("ssh://host:notaport/org/repo", None),
        ("not a url", None),
        ("ssh://host/org/re\npo", None),
        ("", None),
    ];
    let mut wrong = Vec::new();
    for (text, expected) in rows {
        let actual = RepositoryUrl::parse(text);
        if actual.as_ref().map(RepositoryUrl::as_str) != expected {
            wrong.push(format!("{text:?}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
