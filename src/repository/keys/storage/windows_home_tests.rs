//! Windows only: the key store finds its home under the environment the CLI
//! tests give the binary (`tests/support/cli.rs`), where `USERPROFILE` names
//! a temporary folder and the AppData folders are not where the shell
//! registers them. `directories::BaseDirs` answers `None` then, because it
//! needs three known folders; the key store needs only the home, which
//! `user_home` takes from `USERPROFILE` as `std::env::home_dir` does (owner
//! decision 22, Wave 08 Cycle 04). Without that, the CLI's key verbs answered
//! `internal_error` on Windows (Build run 50566527138).
use super::*;
use crate::repository::path_identity::test_support::canonical_tempdir;

#[test]
fn the_cli_tests_environment_gives_the_key_store_a_home() {
    let root = canonical_tempdir();
    // The same variables, each a temporary directory, as the CLI tests set
    // them. Every test runs in its own process under nextest, so the change
    // to this process's environment stays inside the test.
    for name in ["HOME", "USERPROFILE"] {
        // SAFETY: the test's process runs this test alone and starts no thread
        // that reads the environment meanwhile.
        unsafe { std::env::set_var(name, root.path()) };
    }
    for (name, directory) in [("APPDATA", "appdata"), ("LOCALAPPDATA", "localappdata")] {
        let path = root.path().join(directory);
        std::fs::create_dir_all(&path).unwrap();
        // SAFETY: as above.
        unsafe { std::env::set_var(name, &path) };
    }

    let store = KeyStore::for_current_user()
        .expect("the key store finds the USERPROFILE folder as its home");
    // The store keeps the canonical form of its home, the verbatim one on
    // Windows.
    assert_eq!(store.home, std::fs::canonicalize(root.path()).unwrap());
}
