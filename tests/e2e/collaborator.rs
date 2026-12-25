//! Journey 4: a collaborator's clone sees the other's ticket and comments,
//! and retires a ticket the other closed.
use serde_json::{Value, json};

use crate::{
    driver::{Checkout, Remote, disposition, new_id},
    ssh_remote::{FixtureError, SshRemoteFixture},
};

fn comment(checkout: &Checkout, ticket: &str, id: &str, parent: Option<&str>, body: &str) {
    let added = checkout.mutate(
        &["comment", "add", "--id", ticket],
        Some(&json!({"comment_id": id, "parent_id": parent, "body": body})),
        "ok",
        0,
    );
    assert_eq!(added["effects"]["publication"], "published", "{added}");
}

fn comments(checkout: &Checkout, ticket: &str) -> Vec<(String, u64)> {
    let listed = checkout.call(&["comment", "list", "--id", ticket], None, "ok", 0);
    listed["data"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["id"].as_str().unwrap().to_owned(),
                item["depth"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[test]
fn two_clones_share_and_retire() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| -> Result<(), FixtureError> {
        let server = SshRemoteFixture::start()?;
        let remote = Remote(&server);

        // 1. Clone A is a fresh repository on the remote.
        let a = Checkout::git(&server, "a");
        a.onboard_fresh(&server);

        // 2. A creates a ticket and comments on it, which publishes its branch.
        let ticket = new_id();
        let (c1, c2) = (new_id(), new_id());
        let branch = format!("manyhands/ticket/{ticket}");
        let target = format!("refs/heads/{branch}");
        a.mutate(
            &["ticket", "create"],
            Some(&json!({
                "item_id": ticket,
                "title": "Shared by clone A",
                "type": "task",
                "status": "open",
                "body": "Written in clone A.\n",
            })),
            "ok",
            0,
        );
        comment(&a, &ticket, &c1, None, "From clone A.\n");
        assert!(remote.branch(&branch).is_some());

        // 3. Clone B is made after that, so its main holds A's configuration:
        //    an existing repository, which needs its identity set.
        let b = Checkout::git(&server, "b");
        let polled = b.onboard_clone(&server);

        // 4. B's first poll brought A's ticket and comment.
        assert_eq!(
            disposition(&polled, &target).as_deref(),
            Some("materialized"),
            "{polled}"
        );
        let shown = b.call(&["ticket", "show", "--id", &ticket], None, "ok", 0);
        assert_eq!(shown["data"]["title"], "Shared by clone A", "{shown}");
        assert_eq!(comments(&b, &ticket), [(c1.clone(), 0)]);

        // 5. B replies.
        comment(&b, &ticket, &c2, Some(&c1), "From clone B.\n");

        // 6. A polls and reads the reply.
        let polled = a.poll();
        assert_eq!(
            disposition(&polled, &target).as_deref(),
            Some("fast_forwarded"),
            "{polled}"
        );
        assert_eq!(comments(&a, &ticket), [(c1.clone(), 0), (c2.clone(), 1)]);

        // 7. A closes the ticket.
        let closed = a.confirmed(&["ticket", "close", "--id", &ticket], None);
        assert_eq!(closed["data"]["publication"], "published", "{closed}");
        assert_eq!(remote.branch(&branch), None);

        // 8. B sees it closed, then retires it.
        let polled = b.poll();
        assert_eq!(
            disposition(&polled, &target).as_deref(),
            Some("closed"),
            "{polled}"
        );
        assert!(
            b.worktree(&ticket).exists(),
            "a plain poll keeps B's worktree"
        );
        let retired = b.mutate(&["poll", "once", "--retire-completed"], None, "ok", 0);
        assert_eq!(retired["data"]["completion"], "completed", "{retired}");
        let entries: &Vec<Value> = retired["data"]["retirements"].as_array().unwrap();
        assert!(
            entries.iter().any(|entry| entry["state"] == "retired"),
            "{retired}"
        );
        let shown = b.call(&["ticket", "show", "--id", &ticket], None, "ok", 0);
        assert_eq!(shown["data"]["closure"]["state"], "closed", "{shown}");
        assert_eq!(shown["data"]["context"]["kind"], "primary", "{shown}");
        assert!(!b.worktree(&ticket).exists());
        Ok(())
    })
    .unwrap();
}
