//! Journey 1: the golden path, from a clone of an existing remote.
use crate::{
    driver::Checkout,
    ssh_remote::{FixtureError, SshRemoteFixture},
};

#[test]
fn the_golden_path() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| -> Result<(), FixtureError> {
        let server = SshRemoteFixture::start()?;
        // 1. Initialize, add a key, approve the remote.
        let a = Checkout::git(&server, "a");
        a.onboard_fresh(&server);
        let inspected = a.call(&["repo", "inspect"], None, "ok", 0);
        assert_eq!(inspected["data"]["registered"], true, "{inspected}");
        assert_eq!(
            inspected["data"]["configuration"]["publication_remote"], "origin",
            "{inspected}"
        );
        assert_eq!(
            inspected["data"]["identity_state"], "available",
            "{inspected}"
        );
        Ok(())
    })
    .unwrap();
}
