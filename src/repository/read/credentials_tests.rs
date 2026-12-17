use super::*;

const WITH_REMOTE: &str = "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\nintegration = \"pull_request\"\n";
const WITHOUT_REMOTE: &str =
    "format_version = 2\nprimary_branch = \"main\"\nintegration = \"direct\"\n";

fn authority(host: &str, port: u16) -> SshAuthority {
    SshAuthority {
        host: host.to_owned(),
        port,
    }
}

/// Where the repository's publication remote connects, for the fetch and the
/// push endpoint (design Part C, R-8): no host is contacted and no pin read.
#[test]
fn the_publication_authorities() {
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    // (name, configuration, url, pushurl, expected)
    let rows = [
        (
            "an scp-form URL",
            WITH_REMOTE,
            Some("git@example.com:org/repo.git"),
            None,
            Ok(vec![authority("example.com", 22)]),
        ),
        (
            "an ssh URL with a port",
            WITH_REMOTE,
            Some("ssh://git@example.com:2222/org/repo.git"),
            None,
            Ok(vec![authority("example.com", 2222)]),
        ),
        (
            "a push URL on another host",
            WITH_REMOTE,
            Some("git@fetch.example.com:org/repo.git"),
            Some("git@push.example.com:org/repo.git"),
            Ok(vec![
                authority("fetch.example.com", 22),
                authority("push.example.com", 22),
            ]),
        ),
        (
            "a push URL on the same authority",
            WITH_REMOTE,
            Some("git@example.com:org/repo.git"),
            Some("ssh://git@example.com/org/other.git"),
            Ok(vec![authority("example.com", 22)]),
        ),
        (
            "no publication remote",
            WITHOUT_REMOTE,
            Some("git@example.com:org/repo.git"),
            None,
            Err(ResultCode::PublicationRemoteRequired),
        ),
        (
            "a URL that is not SSH",
            WITH_REMOTE,
            Some("https://example.com/org/repo.git"),
            None,
            Err(ResultCode::InvalidRemote),
        ),
        (
            "a push URL that is not SSH",
            WITH_REMOTE,
            Some("git@example.com:org/repo.git"),
            Some("https://example.com/org/repo.git"),
            Err(ResultCode::InvalidRemote),
        ),
        (
            "a publication remote the repository lacks",
            WITH_REMOTE,
            None,
            None,
            Err(ResultCode::InvalidRemote),
        ),
    ];
    for (name, configuration, url, pushurl, expected) in rows {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let repository = git2::Repository::init(&root).unwrap();
        if let Some(url) = url {
            repository.remote("origin", url).unwrap();
        }
        if let Some(pushurl) = pushurl {
            repository
                .remote_set_pushurl("origin", Some(pushurl))
                .unwrap();
        }
        std::fs::create_dir_all(root.join(".manyhands")).unwrap();
        std::fs::write(root.join(".manyhands/config.toml"), configuration).unwrap();
        assert_eq!(
            service
                .publication_authorities(&root)
                .map_err(|error| error.code()),
            expected,
            "{name}"
        );
    }
}
