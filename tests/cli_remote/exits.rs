//! Exit evidence (R-27) for the C4 exit table's codes only a server gives:
//! the transport refusals, `poll_yielding` while a poll holds the
//! reservation, and `discovery_pending` after a publication whose index
//! hand-off the registry refuses. `tests/cli/collaboration_exits.rs`'s
//! `ROWS` name these cases. Every run goes through `scan_output`.
use super::*;
use cli_pair::{CONTEXT, CliPair};
use collaboration::{
    C1, C2, PRIVATE_BODY, R1, R2, R3, R4, add, checkpoints, comment_path, connections, oid,
    private_body, repo_sync, resume,
};
use conflicts::assert_effects;
use remote_world::FAIL_HAND_OFF;
use ssh_remote::{FixtureError, fixed};
use unlock::approve;

pub const CASES: &[ssh_harness::Case] = &[
    ("c4_exits_transport_refusals", c4_exits_transport_refusals),
    (
        "c4_exits_index_hand_off_refused",
        c4_exits_index_hand_off_refused,
    ),
    (
        "c4_exits_poll_holds_the_reservation",
        c4_exits_poll_holds_the_reservation,
    ),
];

/// R-27's exit evidence for the transport codes only a server gives, through
/// `repo sync` on a world whose key is protected. One request meets each in
/// turn and is sent again once its recovery is done: a host not yet approved
/// (`host_approval_required`, offering `host.approve`); a protected key with
/// no terminal to unlock it (`unlock_required`); a server that lets the
/// client in without its selected key (`key_rejected`); and a host that
/// presents another key than the one approved (`host_replacement_required`,
/// offering `host.replace`). Each is blocked, exit 3, with the request's own
/// retry offered and its publication pending, and nothing reaches the
/// server's branches. Meanwhile the request holds its reservation, so a new
/// one is `busy` (Known Limits, `01M4R19PC0T6ZPKM39X9DF26HX`).
fn c4_exits_transport_refusals() -> Result<(), FixtureError> {
    let w = remote_world::World::new()?;
    private_fixture(&w.server);
    let env = CliEnv::new(w.data());
    let root = w.root.to_str().unwrap().to_owned();
    let updates = w.server.receive_updates().len();
    let sync = |request: &str, code: &str, status: i32| {
        checked(
            &env,
            &["repo", "sync", "--repo", &root, "--request-id", request],
            &[],
            code,
            status,
            None,
        )
    };
    let retry = serde_json::json!({"action": "request.retry", "operation_id": null, "arguments": {"request_id": R1}});
    let refused = |code: &str, first: Option<&str>| {
        let value = sync(R1, code, 3);
        assert_eq!(value["outcome"], "blocked");
        assert_effects(&value, &[("publication", "pending")]);
        let recovery = value["recovery"].as_array().unwrap();
        let actions: Vec<_> = recovery.iter().map(|action| &action["action"]).collect();
        match first {
            Some(first) => assert_eq!(actions, [first, "request.retry"]),
            None => assert_eq!(actions, ["request.retry"]),
        }
        assert_eq!(*recovery.last().unwrap(), retry);
        value
    };

    refused("host_approval_required", Some("host.approve"));
    approve(&w)?;
    let holder = refused("unlock_required", None)["operation_id"].clone();
    // The new request is told which operation holds the reservation, and
    // offered to look at it.
    let busy = sync(R2, "busy", 5);
    assert_eq!(
        busy["recovery"],
        serde_json::json!([
            {"action": "request.retry", "operation_id": null, "arguments": {"request_id": R2}},
            {"action": "operation.show", "operation_id": holder, "arguments": {}}
        ])
    );
    assert_eq!(busy["data"]["blocker"]["operation_id"], holder);
    checked(
        &env,
        &["request", "show", "--request-id", R2],
        &[],
        "request_not_found",
        2,
        None,
    );
    w.server.accept_anonymous();
    refused("key_rejected", None);
    w.server.rotate_host_key()?;
    refused("host_replacement_required", Some("host.replace"));
    let record = checked(
        &env,
        &["request", "show", "--request-id", R1],
        &[],
        "ok",
        0,
        Some("request.schema.json"),
    );
    assert_eq!(record["data"]["state"], "accepted");
    assert_eq!(w.server.receive_updates().len(), updates);
    Ok(())
}

/// R-27's exit evidence for `poll_yielding`, staged as Part A stages it
/// (`tests/mutation_remote.rs`,
/// `a_poll_holding_the_reservation_is_poll_yielding_and_leaves_no_record`).
/// A's first `repo sync` makes the repository's remote known to the journal
/// a poll reserves in. A poll then holds the reservation, taken through the
/// public service as the desktop's observer takes it. `repo sync` through
/// the binary yields to it: `poll_yielding`, exit 5, with nothing done, its
/// own retry offered, no request record, and no connection to the server.
fn c4_exits_poll_holds_the_reservation() -> Result<(), FixtureError> {
    use repository::{
        OperationId, RemoteOperationPriority, RemoteOperationTarget, RemoteRefPlan,
        RemoteReservationOutcome, RepositoryService,
    };
    let p = CliPair::new()?;
    let a = &p.a;
    repo_sync(a, R1, "already_applied", 0);
    let service = fixed(RepositoryService::open_at(&a.env.data))?;
    let plan = fixed(RemoteRefPlan::from_configuration("origin", "main"))?;
    let poll = fixed(service.reserve_remote_operation_with_priority(
        &a.root,
        OperationId::new(),
        &RemoteOperationTarget::for_poll(&plan),
        RemoteOperationPriority::Poll,
    ))?;
    assert!(matches!(poll, RemoteReservationOutcome::Reserved(_)));
    let (keys, sockets) = (connections(&p), p.server.accepted_sockets());

    let yielded = repo_sync(a, R2, "poll_yielding", 5);
    assert_eq!(yielded["outcome"], "error");
    assert_eq!(yielded["request_id"], R2);
    assert_effects(&yielded, &[]);
    assert!(yielded["effects"]["commit_oid"].is_null());
    assert_eq!(
        yielded["recovery"],
        serde_json::json!([{"action": "request.retry", "operation_id": null, "arguments": {"request_id": R2}}])
    );
    checked(
        &a.env,
        &["request", "show", "--request-id", R2],
        &[],
        "request_not_found",
        2,
        None,
    );
    assert_eq!(connections(&p), keys);
    assert_eq!(p.server.accepted_sockets(), sockets);
    drop((poll, service));
    Ok(())
}

/// R-27's exit evidence for `discovery_pending`, which follows a
/// publication. A's second comment is published while the registry refuses
/// its index hand-off: `comment add` answers `discovery_pending`, partial,
/// exit 4, written, committed and published, discovery pending, offering
/// `operation resume` of the comment's operation. While the refusal stands,
/// the resume says so again. Once the registry takes it, the resume does the
/// hand-off with no connection and no push, and the comment's own request
/// is finished.
fn c4_exits_index_hand_off_refused() -> Result<(), FixtureError> {
    let p = CliPair::new()?;
    let a = &p.a;
    private_body();
    add(a, R1, C1, None, PRIVATE_BODY, "ok", 0);
    let registry = a.env.data.join(repository::REGISTRY_FILE);
    fixed(fixed(rusqlite::Connection::open(&registry))?.execute_batch(FAIL_HAND_OFF))?;
    let pushes = remote_world::accepted(&p.server);
    let owed = add(a, R2, C2, None, PRIVATE_BODY, "discovery_pending", 4);
    let checkpoint = a.tip(CONTEXT)?.ok_or(FixtureError)?;
    assert_eq!(owed["outcome"], "partial");
    assert_effects(
        &owed,
        &[
            ("write", "written"),
            ("checkpoint", "committed"),
            ("discovery", "pending"),
            ("publication", "published"),
        ],
    );
    assert_eq!(oid(&owed["effects"]["commit_oid"]), checkpoint);
    assert_eq!(owed["data"]["publication"], "published");
    let comment = owed["operation_id"].as_str().unwrap().to_owned();
    let recovery = owed["recovery"].as_array().unwrap();
    assert_eq!(recovery.len(), 1, "{owed}");
    assert_eq!(recovery[0]["action"], "operation.resume");
    assert_eq!(recovery[0]["operation_id"], comment.as_str());
    assert_eq!(p.served(CONTEXT)?, Some(checkpoint));
    assert_eq!(remote_world::accepted(&p.server), pushes + 1);

    let still = resume(a, &comment, R3, "discovery_pending", 4);
    assert_eq!(still["recovery"][0]["action"], "operation.resume");
    fixed(
        fixed(rusqlite::Connection::open(&registry))?.execute_batch("DROP TRIGGER fail_handoff"),
    )?;
    let opened = connections(&p);
    let resumed = resume(a, &comment, R4, "ok", 0);
    assert_effects(
        &resumed,
        &[("discovery", "current"), ("publication", "published")],
    );
    assert_eq!(oid(&resumed["effects"]["commit_oid"]), checkpoint);
    assert!(resumed["recovery"].as_array().unwrap().is_empty());
    assert_eq!(connections(&p), opened);
    let again = add(a, R2, C2, None, PRIVATE_BODY, "ok", 0);
    assert_eq!(again["data"]["publication"], "published");
    assert_eq!(remote_world::accepted(&p.server), pushes + 1);
    assert_eq!(
        checkpoints(&a.repo()?, checkpoint, &comment_path(C2))?,
        [checkpoint]
    );
    Ok(())
}
