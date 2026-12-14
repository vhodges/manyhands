//! `comment add` with project-defined front-matter keys: what it writes, how
//! its retries and its receipt treat them, and what it refuses.
//!
//! The repository here has no publication remote, so a comment is
//! checkpointed and its receipt proved, and its publication stays pending:
//! no server is needed. A comment with keys reaches `published` only over
//! SSH, which `comment_publication` covers.

use manyhands::{
    canonical::metadata::{MetadataChange, MetadataPatch},
    repository::{
        AuthoringKind, CommentAddInput, FailurePoint, Mutation, MutationDataDto, RequestState,
    },
    results::{CheckpointEffect, Effects, Envelope, Outcome, PublicationEffect, ResultCode},
};

use crate::support::{
    FailOnce,
    items::{self, COMMENT_A, TICKET_A},
    mutation::{REQUEST_1, World},
};

fn patch(entries: &[(&str, serde_json::Value)]) -> MetadataPatch {
    MetadataPatch {
        entries: entries
            .iter()
            .map(|(key, value)| ((*key).to_owned(), MetadataChange::Set(value.clone())))
            .collect(),
    }
}

fn reviewed_and_wave() -> MetadataPatch {
    patch(&[
        ("reviewed", serde_json::json!(true)),
        ("wave", serde_json::json!(3)),
    ])
}

/// An add of `COMMENT_A` to `TICKET_A` that carries `metadata`.
fn add(world: &World, metadata: MetadataPatch) -> Mutation {
    Mutation::CommentAdd(CommentAddInput {
        root: world.root.clone(),
        kind: AuthoringKind::Ticket,
        id: items::item_id(TICKET_A),
        comment_id: items::item_id(COMMENT_A),
        parent_id: None,
        body: "A comment that carries keys.\n".to_owned(),
        created_by: None,
        metadata,
    })
}

fn comment_path() -> String {
    format!(".manyhands/comments/{TICKET_A}/{COMMENT_A}.md")
}

/// The comment's file in the ticket's editing context.
fn written(world: &World) -> Option<String> {
    world.context_source(TICKET_A, &comment_path())
}

/// The comment's file at the tip of the ticket's branch.
fn committed(world: &World) -> Option<String> {
    let repository = git2::Repository::open(&world.root).unwrap();
    let tip = world.branch_tip(TICKET_A)?;
    let tree = repository.find_commit(tip).unwrap().tree().unwrap();
    let entry = tree.get_path(std::path::Path::new(&comment_path())).ok()?;
    let blob = repository.find_blob(entry.id()).unwrap();
    Some(String::from_utf8(blob.content().to_vec()).unwrap())
}

/// The checkpoint the comment's binding holds the receipt of.
fn receipt_of(world: &World) -> Option<String> {
    items::index(world.data.path())
        .query_row(
            "SELECT checkpoint_oid FROM comment_publication_bindings",
            [],
            |row| row.get(0),
        )
        .ok()
}

fn assert_saved_and_pending(world: &World, envelope: &Envelope<MutationDataDto>, what: &str) {
    assert_eq!(
        (envelope.outcome, envelope.code),
        (Outcome::Success, ResultCode::Ok),
        "{what}: {envelope:?}"
    );
    assert_eq!(
        envelope.effects.checkpoint,
        CheckpointEffect::Committed,
        "{what}"
    );
    assert_eq!(
        envelope.effects.publication,
        PublicationEffect::Pending,
        "{what}"
    );
    assert_eq!(
        envelope.effects.commit_oid,
        world.branch_tip(TICKET_A).map(|tip| tip.to_string()),
        "{what}"
    );
    let Some(MutationDataDto::Comment(data)) = envelope.data.as_ref() else {
        panic!("{what}: a comment's data");
    };
    assert_eq!(data.publication, PublicationEffect::Pending, "{what}");
    assert_eq!(world.pending_journal_rows(), 0, "{what}");
}

#[test]
fn a_comment_with_metadata_is_checkpointed_and_proved() {
    let world = World::new();
    let envelope = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));

    assert_saved_and_pending(&world, &envelope, "the add");
    let file = written(&world).expect("the comment's file");
    assert!(file.contains("reviewed: true\nwave: 3\n"), "{file}");
    assert_eq!(committed(&world), Some(file));
    assert_eq!(world.branch_commits(TICKET_A), 1);
    // The receipt was proved against the checkpoint, and recorded.
    assert_eq!(
        receipt_of(&world),
        world.branch_tip(TICKET_A).map(|tip| tip.to_string())
    );
    assert_eq!(
        world.record(REQUEST_1).expect("a record").state,
        RequestState::Finished
    );
}

#[test]
fn a_finished_comment_with_metadata_replays_its_stored_answer() {
    let world = World::new();
    let first = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));
    assert_saved_and_pending(&world, &first, "the add");
    let file = written(&world).expect("the comment's file");
    assert!(file.contains("reviewed: true\nwave: 3\n"), "{file}");
    let tip = world.branch_tip(TICKET_A);
    let record = world.record(REQUEST_1);

    let replay = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));
    assert_eq!(replay, first);
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(written(&world), Some(file));
    assert_eq!(world.record(REQUEST_1), record);
}

/// Regression guard: it passes before the comment write carries the patch,
/// because the binding's digest already names it.
#[test]
fn the_same_comment_request_with_another_metadata_patch_is_a_mismatch() {
    let world = World::new();
    let first = world.execute(
        REQUEST_1,
        add(&world, patch(&[("wave", serde_json::json!(3))])),
    );
    assert_eq!(first.outcome, Outcome::Success, "{first:?}");
    let tip = world.branch_tip(TICKET_A);
    let file = written(&world);
    let record = world.record(REQUEST_1);

    let changed = world.execute(
        REQUEST_1,
        add(&world, patch(&[("wave", serde_json::json!(4))])),
    );
    assert_eq!(
        (changed.outcome, changed.code),
        (Outcome::Error, ResultCode::RequestMismatch)
    );
    assert_eq!(changed.effects, Effects::not_requested());
    assert_eq!(changed.operation_id, None);
    // No patch is another request too.
    let none = world.execute(REQUEST_1, add(&world, MetadataPatch::default()));
    assert_eq!(none.code, ResultCode::RequestMismatch);
    assert_eq!(world.branch_tip(TICKET_A), tip);
    assert_eq!(written(&world), file);
    assert_eq!(world.record(REQUEST_1), record);
}

/// A world whose service fails once, after the comment's file is written
/// and before its checkpoint is committed.
fn failing_before_the_checkpoint() -> World {
    World::with_service(|data| {
        FailOnce::at(FailurePoint::BeforeCheckpointCommit).open_service(data)
    })
}

#[test]
fn a_comment_with_metadata_retried_before_its_checkpoint_is_checkpointed_once() {
    let mut world = failing_before_the_checkpoint();
    let first = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));
    // Stopped: the file is written, nothing is committed.
    assert_ne!(first.outcome, Outcome::Success, "{first:?}");
    assert_eq!(world.branch_commits(TICKET_A), 0);
    let file = written(&world).expect("the comment's file");
    assert!(file.contains("reviewed: true\nwave: 3\n"), "{file}");
    assert_eq!(world.pending_journal_rows(), 1);

    world.reopen();
    let retry = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));
    assert_saved_and_pending(&world, &retry, "the retry");
    assert_eq!(retry.operation_id, first.operation_id);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(written(&world), Some(file.clone()));
    assert_eq!(committed(&world), Some(file));
    assert_eq!(
        receipt_of(&world),
        world.branch_tip(TICKET_A).map(|tip| tip.to_string())
    );
}

#[test]
fn a_comment_retry_that_finds_other_extra_keys_is_occupied() {
    let mut world = failing_before_the_checkpoint();
    let first = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));
    assert_ne!(first.outcome, Outcome::Success, "{first:?}");
    let file = written(&world).expect("the comment's file");
    assert!(file.contains("reviewed: true\nwave: 3\n"), "{file}");

    // Someone edits a key between the write and the checkpoint.
    let edited = file.replace("reviewed: true", "reviewed: false");
    std::fs::write(world.worktree(TICKET_A).join(comment_path()), &edited).unwrap();

    world.reopen();
    let retry = world.execute(REQUEST_1, add(&world, reviewed_and_wave()));
    // The file the first attempt wrote is still there, so the answer is a
    // partial one, as it is for any request that stopped after its write.
    assert_eq!(
        (retry.outcome, retry.code),
        (Outcome::Partial, ResultCode::OccupiedPath),
        "{retry:?}"
    );
    assert_eq!(retry.effects.checkpoint, CheckpointEffect::Pending);
    assert_eq!(retry.effects.commit_oid, None);
    assert_eq!(world.branch_commits(TICKET_A), 0);
    assert_eq!(written(&world), Some(edited));
    assert_eq!(receipt_of(&world), None);
}

#[test]
fn a_refused_comment_metadata_patch_writes_nothing() {
    let world = World::new();
    let mut too_deep = serde_json::json!("leaf");
    for _ in 0..65 {
        too_deep = serde_json::Value::Array(vec![too_deep]);
    }
    let cases: [(&str, MetadataPatch); 4] = [
        (
            "the author key",
            patch(&[("author", serde_json::json!("someone"))]),
        ),
        (
            "the creator key",
            patch(&[(
                "created_by",
                serde_json::json!("Someone <s@example.invalid>"),
            )]),
        ),
        (
            "a remove in an add",
            MetadataPatch {
                entries: vec![("wave".to_owned(), MetadataChange::Remove)],
            },
        ),
        ("a value 65 deep", patch(&[("deep", too_deep)])),
    ];
    for (what, metadata) in cases {
        let refused = world.execute(REQUEST_1, add(&world, metadata));
        assert_eq!(
            (refused.outcome, refused.code),
            (Outcome::Error, ResultCode::InvalidInput),
            "{what}: {refused:?}"
        );
        assert_eq!(refused.effects, Effects::not_requested(), "{what}");
        assert_eq!(refused.operation_id, None, "{what}");
        assert!(written(&world).is_none(), "{what}: a file");
        assert!(world.record(REQUEST_1).is_none(), "{what}: a record");
        assert_eq!(world.pending_journal_rows(), 0, "{what}");
        assert_eq!(world.request_rows(), 0, "{what}");
        assert_eq!(world.branch_commits(TICKET_A), 0, "{what}");
        assert_eq!(receipt_of(&world), None, "{what}");
    }
}
