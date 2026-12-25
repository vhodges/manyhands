//! Journey 2: a new repository, shared the documented way: the person pushes
//! the first main branch with Git, and Manyhands publishes the rest.
use serde_json::json;

use crate::{
    driver::{Checkout, Remote, disposition, identity, new_id},
    ssh_remote::{FixtureError, SshRemoteFixture},
};

#[test]
fn a_new_repository_shared_the_documented_way() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| -> Result<(), FixtureError> {
        // 1. A remote with no main branch yet.
        let server = SshRemoteFixture::start()?;
        let remote = Remote(&server);
        git2::Repository::open_bare(server.repository_path())
            .unwrap()
            .find_reference("refs/heads/main")
            .unwrap()
            .delete()
            .unwrap();
        assert_eq!(remote.branch("main"), None);

        // 2. Create a repository and work in it with no remote.
        let a = Checkout::empty("new");
        a.confirmed(
            &["repo", "create"],
            Some(&json!({"primary_branch": "main", "identity": identity()})),
        );
        let ticket = new_id();
        a.mutate(
            &["ticket", "create"],
            Some(&json!({
                "item_id": ticket,
                "title": "A new repository's ticket",
                "type": "task",
                "status": "open",
                "body": "Created before any remote.\n",
            })),
            "ok",
            0,
        );

        // 3. A key, the remote, its host.
        a.select_key(&server);
        a.mutate(
            &["remote", "add"],
            Some(&json!({"name": "origin", "url": server.url()})),
            "ok",
            0,
        );
        a.mutate(
            &["remote", "select"],
            Some(&json!({"name": "origin"})),
            "ok",
            0,
        );
        a.approve_host(&server);

        // 4. The first poll of the empty remote.
        let polled = a.poll();
        assert_eq!(
            disposition(&polled, "refs/heads/main").as_deref(),
            Some("history_unknown"),
            "{polled}"
        );

        // 5. The person pushes the first main branch with Git.
        let local = a.git_repository();
        let mut anonymous = local
            .remote_anonymous(server.repository_path().to_str().unwrap())
            .unwrap();
        anonymous
            .push(&["refs/heads/main:refs/heads/main"], None)
            .unwrap();
        assert_eq!(remote.branch("main"), a.branch("main"));

        // 6. The next poll reads main as current.
        let polled = a.poll();
        assert_eq!(
            disposition(&polled, "refs/heads/main").as_deref(),
            Some("current"),
            "{polled}"
        );

        // 7. Manyhands publishes the rest.
        let closed = a.confirmed(&["ticket", "close", "--id", &ticket], None);
        assert_eq!(closed["data"]["publication"], "published", "{closed}");
        let on_main = remote
            .file("main", &format!(".manyhands/tickets/{ticket}/ticket.md"))
            .expect("the server's main holds the closed ticket");
        assert!(on_main.contains("closed_at:"), "{on_main}");
        assert_eq!(remote.branch("main"), a.branch("main"));
        Ok(())
    })
    .unwrap();
}
