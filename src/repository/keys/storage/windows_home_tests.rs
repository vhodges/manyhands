//! Windows only, diagnostic (R-8): whether the key store finds a home under
//! the environment the CLI tests give the binary (`tests/support/cli.rs`).
//! On Windows `directories` reads the profile through
//! `SHGetKnownFolderPath`, not through these variables, so the test records
//! what it returns and which step of `KeyStore::for_current_user` fails, so
//! that a filtered Windows run shows the cause of the CLI's key verbs
//! answering `internal_error` (design F-12, U-3).
use super::*;

#[test]
fn the_cli_tests_environment_gives_the_key_store_a_home() {
    let root = tempfile::tempdir().unwrap();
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

    let mut findings = Vec::new();
    let mut notes = vec![format!("the variables name {:?}", root.path())];

    let base = directories::BaseDirs::new();
    match &base {
        Some(dirs) => notes.push(format!(
            "step 1: BaseDirs::new() returned the home {:?} (the temporary one is {:?})",
            dirs.home_dir(),
            root.path()
        )),
        None => findings.push(
            "step 1 failed: directories::BaseDirs::new() returned None, so for_current_user \
             answers HomeUnavailable before it looks at the path"
                .to_owned(),
        ),
    }

    match KeyStore::for_current_user() {
        Ok(store) => notes.push(format!(
            "step 2: KeyStore::for_current_user() succeeded with the home {:?}",
            store.home
        )),
        Err(error) => {
            findings.push(format!(
                "step 2 failed: KeyStore::for_current_user() returned {error:?}"
            ));
            if let Some(dirs) = &base {
                let home = dirs.home_dir();
                findings.push(format!(
                    "step 3: the home {home:?} is_absolute={} exists={}; canonicalize returned {:?}",
                    home.is_absolute(),
                    home.exists(),
                    home.canonicalize()
                ));
            }
        }
    }

    assert!(
        findings.is_empty(),
        "the key store has no home under the CLI tests' environment:\n{}\n(recorded:\n{})",
        findings.join("\n"),
        notes.join("\n")
    );
}
