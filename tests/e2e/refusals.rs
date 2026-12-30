//! Journey 5: refusals, and a changed host key.
use serde_json::json;

use crate::{
    driver::{Checkout, Remote, listed, new_id, new_request, presented},
    ssh_remote::{FixtureError, SshRemoteFixture},
};

const PASSPHRASE: &str = "an e2e passphrase";

fn create(checkout: &Checkout, id: &str, title: &str, deps: &[&str]) {
    checkout.mutate(
        &["ticket", "create"],
        Some(&json!({
            "item_id": id,
            "title": title,
            "type": "task",
            "status": "open",
            "body": "A refusals ticket.\n",
            "deps": deps,
        })),
        "ok",
        0,
    );
}

#[test]
fn refusals_and_a_changed_host_key() {
    crate::support::git_home::isolated();
    crate::ssh_harness::signals::run_case(|| -> Result<(), FixtureError> {
        let server = SshRemoteFixture::start()?;
        let remote = Remote(&server);
        let a = Checkout::git(&server, "a");
        a.onboard_fresh(&server);

        // 1. A stale save is refused and changes nothing.
        let x = new_id();
        let x_branch = format!("manyhands/ticket/{x}");
        create(&a, &x, "Saved twice", &[]);
        let shown = a.call(&["ticket", "show", "--id", &x], None, "ok", 0);
        let observation = shown["data"]["observation"].clone();
        a.mutate(
            &["ticket", "save", "--id", &x],
            Some(&json!({"observation": observation, "body": "The first save.\n"})),
            "ok",
            0,
        );
        let tip = a.branch(&x_branch);
        assert!(tip.is_some());
        let refused = a.mutate(
            &["ticket", "save", "--id", &x],
            Some(&json!({"observation": observation, "body": "The stale save.\n"})),
            "external_change",
            3,
        );
        assert_eq!(a.branch(&x_branch), tip, "{refused}");
        let shown = a.call(&["ticket", "show", "--id", &x], None, "ok", 0);
        assert_eq!(shown["data"]["body"], "The first save.\n", "{shown}");
        let added = a.mutate(
            &["comment", "add", "--id", &x],
            Some(&json!({
                "comment_id": new_id(),
                "parent_id": null,
                "body": "Publishes the ticket's branch.\n",
            })),
            "ok",
            0,
        );
        assert_eq!(added["effects"]["publication"], "published", "{added}");
        assert!(remote.branch(&x_branch).is_some());

        // 2. A dependency decides what is ready and what is blocked.
        let (p, q) = (new_id(), new_id());
        create(&a, &p, "The dependency", &[]);
        create(&a, &q, "The dependent", &[&p]);
        let ready = a.call(&["ticket", "list", "--ready"], None, "ok", 0);
        assert!(listed(&ready).contains(&p), "{ready}");
        assert!(!listed(&ready).contains(&q), "{ready}");
        let blocked = a.call(&["ticket", "list", "--blocked"], None, "ok", 0);
        assert!(listed(&blocked).contains(&q), "{blocked}");
        assert!(!listed(&blocked).contains(&p), "{blocked}");

        // 3. A changed host key stops a close; replacing the pin finishes it.
        let close = ["ticket", "close", "--id", p.as_str()];
        let preview = a.prepared(&close, None);
        let confirmation = preview["data"]["confirmation_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let old = server.host_identity().sha256;
        let main_before = remote.branch("main");
        server.rotate_host_key()?;
        let request = new_request();
        let stopped = a.mutate_as(
            &request,
            &[&close[..], &["--confirm", &confirmation][..]].concat(),
            None,
            "host_replacement_required",
            3,
        );
        assert_eq!(remote.branch("main"), main_before, "{stopped}");
        let shown = a.call(&["ticket", "show", "--id", &p], None, "ok", 0);
        assert_eq!(shown["data"]["closure"]["state"], "open", "{shown}");
        let observed = a.call(&["host", "observe"], None, "ok", 0);
        assert_eq!(observed["data"]["pinned_fingerprint"], old, "{observed}");
        assert_ne!(
            observed["data"]["presented_fingerprint"], observed["data"]["pinned_fingerprint"],
            "{observed}"
        );
        let mut input = presented(&observed);
        input["old_fingerprint"] = json!(old);
        a.confirmed(&["host", "replace"], Some(&input));
        let done = a.mutate_as(&request, &close, None, "ok", 0);
        assert_eq!(done["data"]["publication"], "published", "{done}");
        let made_ready = done["data"]["made_ready"].to_string();
        assert!(made_ready.contains(&q), "{done}");
        let ready = a.call(&["ticket", "list", "--ready"], None, "ok", 0);
        assert!(listed(&ready).contains(&q), "{ready}");

        // 4. A protected key cannot be unlocked with no terminal, last: it
        //    fences the repository, and nothing more reaches the server.
        let directory = tempfile::tempdir().unwrap();
        let private = directory.path().join("protected");
        let public = directory.path().join("protected.pub");
        let key = ssh_key::PrivateKey::random(
            &mut ssh_key::rand_core::OsRng,
            ssh_key::Algorithm::Ed25519,
        )
        .unwrap();
        let mut salt = vec![0; 16];
        ssh_key::rand_core::RngCore::fill_bytes(&mut ssh_key::rand_core::OsRng, &mut salt);
        let encrypted = key
            .encrypt_with(
                ssh_key::Cipher::Aes256Ctr,
                ssh_key::Kdf::Bcrypt { salt, rounds: 1 },
                ssh_key::rand_core::RngCore::next_u32(&mut ssh_key::rand_core::OsRng),
                PASSPHRASE,
            )
            .unwrap();
        std::fs::write(
            &private,
            encrypted
                .to_openssh(ssh_key::LineEnding::LF)
                .unwrap()
                .as_bytes(),
        )
        .unwrap();
        std::fs::write(
            &public,
            format!("{}\n", key.public_key().to_openssh().unwrap()),
        )
        .unwrap();
        let imported = a.mutate(
            &["key", "import"],
            Some(&json!({
                "label": "Protected key",
                "private_key_path": private,
                "public_key_path": public,
            })),
            "ok",
            0,
        );
        let id = imported["data"]["id"].as_str().unwrap().to_owned();
        a.mutate(&["key", "select", "--key-id", &id], None, "ok", 0);
        a.mutate(&["poll", "once"], None, "unlock_required", 3);
        let tip = remote.branch(&x_branch);
        let comment = new_id();
        let partial = a.mutate(
            &["comment", "add", "--id", &x],
            Some(&json!({
                "comment_id": comment,
                "parent_id": null,
                "body": "Saved, but not published.\n",
            })),
            "unlock_required",
            4,
        );
        assert_eq!(partial["outcome"], "partial", "{partial}");
        assert_eq!(partial["effects"]["checkpoint"], "committed", "{partial}");
        assert_eq!(remote.branch(&x_branch), tip, "{partial}");
        let listed_comments = a.call(&["comment", "list", "--id", &x], None, "ok", 0);
        assert!(
            listed(&listed_comments).contains(&comment),
            "{listed_comments}"
        );
        Ok(())
    })
    .unwrap();
}
