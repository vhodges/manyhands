//! Journey 3: a close and a promote made with no remote, published once the
//! remote is approved.
use serde_json::json;

use crate::{
    driver::{Checkout, Remote, disposition, identity, new_id},
    ssh_remote::{FixtureError, SshRemoteFixture},
};

#[test]
fn closed_and_promoted_offline_then_published() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| -> Result<(), FixtureError> {
        let server = SshRemoteFixture::start()?;
        let remote = Remote(&server);
        let main_before = remote.branch("main");

        // 1. A clone enabled with no publication remote, no key.
        let a = Checkout::git(&server, "a");
        a.confirmed(
            &["repo", "enable"],
            Some(&json!({"primary_branch": "main", "identity": identity()})),
        );

        // 2. Close a ticket: it finishes locally and its publication is pending.
        let ticket = new_id();
        a.mutate(
            &["ticket", "create"],
            Some(&json!({
                "item_id": ticket,
                "title": "Closed offline",
                "type": "task",
                "status": "open",
                "body": "Closed while local only.\n",
            })),
            "ok",
            0,
        );
        let close = ["ticket", "close", "--id", ticket.as_str()];
        let preview = a.prepared(&close, None);
        assert_eq!(
            preview["data"]["details"]["publication"], "pending_no_remote",
            "{preview}"
        );
        let confirmation = preview["data"]["confirmation_id"].as_str().unwrap();
        let closed = a.mutate(
            &[&close[..], &["--confirm", confirmation][..]].concat(),
            None,
            "ok",
            0,
        );
        assert_eq!(closed["data"]["publication"], "pending", "{closed}");
        assert_eq!(
            closed["data"]["publication_pending"], "no_publication_remote",
            "{closed}"
        );

        // 3. Promote a document the same way.
        let document = new_id();
        let path = "docs/e2e/offline.md";
        a.mutate(
            &["document", "create"],
            Some(&json!({
                "item_id": document,
                "path": path,
                "title": "Promoted offline",
                "body": "Promoted while local only.\n",
            })),
            "ok",
            0,
        );
        let promoted = a.confirmed(&["document", "promote", "--id", &document], None);
        assert_eq!(promoted["effects"]["publication"], "pending", "{promoted}");
        assert_eq!(
            remote.branch("main"),
            main_before,
            "nothing reached the server"
        );

        // 4. Add a key, select the remote and approve its host, then publish.
        a.select_key(&server);
        a.mutate(
            &["remote", "select"],
            Some(&json!({"name": "origin"})),
            "ok",
            0,
        );
        a.approve_host(&server);
        let polled = a.poll();
        assert_eq!(
            disposition(&polled, "refs/heads/main").as_deref(),
            Some("local_ahead"),
            "{polled}"
        );
        a.sync();

        // 5. The server's main holds both.
        let ticket_file = remote
            .file("main", &format!(".manyhands/tickets/{ticket}/ticket.md"))
            .expect("the server's main holds the closed ticket");
        assert!(ticket_file.contains("closed_at:"), "{ticket_file}");
        let document_file = remote
            .file("main", path)
            .expect("the server's main holds the promoted document");
        assert!(
            document_file.ends_with("Promoted while local only.\n"),
            "{document_file}"
        );
        assert_eq!(remote.branch("main"), a.branch("main"));
        Ok(())
    })
    .unwrap();
}
