//! Journey 1: the golden path, from a clone of an existing remote.
use serde_json::json;

use crate::{
    driver::{Checkout, Remote, listed, new_id},
    ssh_remote::{FixtureError, SshRemoteFixture},
};

#[test]
fn the_golden_path() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| -> Result<(), FixtureError> {
        let server = SshRemoteFixture::start()?;
        let remote = Remote(&server);
        let a = Checkout::git(&server, "a");

        // 1. Initialize, add a key, approve the remote.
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

        // 2. Create a ticket.
        let ticket = new_id();
        let created = a.mutate(
            &["ticket", "create"],
            Some(&json!({
                "item_id": ticket,
                "title": "Golden path ticket",
                "type": "task",
                "status": "open",
                "body": "The first body.\n",
            })),
            "ok",
            0,
        );
        assert!(created["data"]["slug"].is_string(), "{created}");
        assert_eq!(created["effects"]["checkpoint"], "committed", "{created}");

        // 3. Update it.
        let shown = a.call(&["ticket", "show", "--id", &ticket], None, "ok", 0);
        a.mutate(
            &["ticket", "save", "--id", &ticket],
            Some(&json!({
                "observation": shown["data"]["observation"],
                "status": "in_progress",
                "body": "The saved body.\n",
            })),
            "ok",
            0,
        );
        let shown = a.call(&["ticket", "show", "--id", &ticket], None, "ok", 0);
        assert_eq!(shown["data"]["status"], "in_progress", "{shown}");
        assert_eq!(shown["data"]["body"], "The saved body.\n", "{shown}");

        // 4. Add a comment: it publishes the ticket's branch.
        let ticket_branch = format!("manyhands/ticket/{ticket}");
        assert_eq!(remote.branch(&ticket_branch), None);
        let comment = new_id();
        let added = a.mutate(
            &["comment", "add", "--id", &ticket],
            Some(&json!({
                "comment_id": comment,
                "parent_id": null,
                "body": "A comment on the golden path.\n",
            })),
            "ok",
            0,
        );
        assert_eq!(added["effects"]["publication"], "published", "{added}");
        let comment_text = remote
            .file(
                &ticket_branch,
                &format!(".manyhands/comments/{ticket}/{comment}.md"),
            )
            .unwrap_or_else(|| panic!("the server's ticket branch holds no comment {comment}"));
        assert!(
            comment_text.contains("A comment on the golden path."),
            "{comment_text}"
        );

        // 5. Create a document, then update it.
        let document = new_id();
        let path = "docs/e2e/guide.md";
        a.mutate(
            &["document", "create"],
            Some(&json!({
                "item_id": document,
                "path": path,
                "title": "Golden path guide",
                "body": "The guide.\n",
            })),
            "ok",
            0,
        );
        let shown = a.call(&["document", "show", "--id", &document], None, "ok", 0);
        assert_eq!(shown["data"]["title"], "Golden path guide", "{shown}");
        assert_eq!(shown["data"]["body"], "The guide.\n", "{shown}");
        a.mutate(
            &["document", "save", "--id", &document],
            Some(&json!({
                "observation": shown["data"]["observation"],
                "body": "The edited guide.\n",
            })),
            "ok",
            0,
        );
        let shown = a.call(&["document", "show", "--id", &document], None, "ok", 0);
        assert_eq!(shown["data"]["body"], "The edited guide.\n", "{shown}");

        // 6. List the open tickets.
        let open = a.call(&["ticket", "list", "--closure", "open"], None, "ok", 0);
        assert!(listed(&open).contains(&ticket), "{open}");

        // 7. Close the ticket: main holds the closure, its branch is gone.
        let closed = a.confirmed(&["ticket", "close", "--id", &ticket], None);
        assert_eq!(closed["data"]["publication"], "published", "{closed}");
        assert_eq!(closed["data"]["cleanup"], "complete", "{closed}");
        let on_main = remote
            .file("main", &format!(".manyhands/tickets/{ticket}/ticket.md"))
            .expect("the server's main holds the closed ticket");
        assert!(on_main.contains("closed_at:"), "{on_main}");
        assert_eq!(
            remote.branch(&ticket_branch),
            None,
            "the server's ticket branch is gone"
        );

        // 8. Promote the document: main holds it, the local context is gone.
        let promoted = a.confirmed(&["document", "promote", "--id", &document], None);
        assert_eq!(
            promoted["effects"]["publication"], "published",
            "{promoted}"
        );
        let on_main = remote
            .file("main", path)
            .expect("the server's main holds the promoted document");
        assert!(on_main.ends_with("The edited guide.\n"), "{on_main}");
        assert_eq!(a.branch(&format!("manyhands/document/{document}")), None);
        assert!(!a.worktree(&document).exists());

        // 9. The closed ticket is listed as closed, nothing is left running.
        let closed_list = a.call(&["ticket", "list", "--closure", "closed"], None, "ok", 0);
        assert!(listed(&closed_list).contains(&ticket), "{closed_list}");
        let open = a.call(&["ticket", "list", "--closure", "open"], None, "ok", 0);
        assert!(!listed(&open).contains(&ticket), "{open}");
        let inspected = a.call(&["repo", "inspect"], None, "ok", 0);
        assert_eq!(
            inspected["data"]["operations"].as_array().map(Vec::len),
            Some(0),
            "{inspected}"
        );
        Ok(())
    })
    .unwrap();
}
