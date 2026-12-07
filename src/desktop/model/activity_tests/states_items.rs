//! P1 for S5 to S8: the unshared list's problems and items, the Retire…
//! offers and the retirement events.

use manyhands::{
    canonical::ItemId,
    repository::{AuthoringKind, PollDisposition},
};

use super::{
    super::support::{ITEM, ROOT},
    world::{
        DOCUMENT, DOCUMENT_SHORT, SHORT, Want, World, assert_rows, counted, operation, quiet,
        target, want,
    },
};
use crate::desktop::model::{
    activity::{
        rows::{ActivityAction as Act, ItemRef, Kind, RowKey, Target},
        states::ShareState,
    },
    operations::Entered,
    polling::{
        Answer, AttemptTarget, Clock, Disposition, PollAttempt, TargetKind, Unshared,
        entry::RetireOffer,
    },
};

/// A case: its name, whether items are titled, what the list says, how each
/// share stands and the rows it must make.
type Reminder = (
    &'static str,
    bool,
    Vec<AttemptTarget>,
    Vec<(Target, ShareState)>,
    Vec<Want>,
);

fn id() -> ItemId {
    ITEM.parse().unwrap()
}

fn document() -> ItemId {
    DOCUMENT.parse().unwrap()
}

fn item_ref(kind: AuthoringKind, id: &ItemId) -> ItemRef {
    ItemRef {
        root: ROOT.to_owned(),
        kind,
        id: id.clone(),
    }
}

fn found(target: AttemptTarget, id: Option<ItemId>, kind: Option<TargetKind>) -> AttemptTarget {
    AttemptTarget {
        item_id: id,
        kind,
        ..target
    }
}

fn main_target(disposition: Disposition) -> AttemptTarget {
    AttemptTarget {
        item_id: None,
        kind: None,
        disposition,
        main: true,
    }
}

/// S5: a problem row for each problem of the unshared list, keyed by its
/// target (R-17); Open only when the target has an ID and a kind.
pub(super) fn problems() {
    let guidance = |disposition: PollDisposition| disposition.guidance();
    let dirty = format!("Dirty: {}", guidance(PollDisposition::Dirty));
    let malformed = format!("Malformed: {}", guidance(PollDisposition::Malformed));
    let not_reached = format!("Not reached: {}", guidance(PollDisposition::NotReached));
    let key = |target| RowKey::Problem {
        root: ROOT.to_owned(),
        target,
    };
    let ticket = AuthoringKind::Ticket;
    let open = |kind: AuthoringKind, id: &ItemId| Act::OpenItem(item_ref(kind, id));
    let cases: Vec<(&str, bool, Vec<AttemptTarget>, Vec<Want>)> = vec![
        (
            "a titled ticket",
            true,
            vec![target(Disposition::Dirty)],
            vec![
                want(
                    key(Target::Item(id())),
                    Kind::Failure,
                    "“Plan” needs a look",
                )
                .desc("It has changes on this computer that aren't saved yet.")
                .repo("demo")
                .button(open(ticket, &id()), "Open", true)
                .detail(&[&dirty])
                .item(ticket)
                .group(counted(&[ROOT])),
            ],
        ),
        (
            "an untitled ticket, and a document",
            false,
            vec![
                target(Disposition::Dirty),
                found(
                    target(Disposition::Malformed),
                    Some(document()),
                    Some(TargetKind::Document),
                ),
            ],
            vec![
                want(
                    key(Target::Item(id())),
                    Kind::Failure,
                    &format!("The ticket {SHORT} needs a look"),
                )
                .desc("It has changes on this computer that aren't saved yet.")
                .repo("demo")
                .button(open(ticket, &id()), "Open", true)
                .detail(&[&dirty])
                .item(ticket)
                .group(counted(&[ROOT])),
                want(
                    key(Target::Item(document())),
                    Kind::Failure,
                    &format!("The document {DOCUMENT_SHORT} needs a look"),
                )
                .desc("Its file can't be read as a ticket or document.")
                .repo("demo")
                .button(open(AuthoringKind::Document, &document()), "Open", true)
                .detail(&[&malformed])
                .item_of(document(), AuthoringKind::Document)
                .group(counted(&[ROOT])),
            ],
        ),
        (
            "an ID with no kind",
            true,
            vec![found(target(Disposition::NotReached), Some(id()), None)],
            vec![
                want(
                    key(Target::Item(id())),
                    Kind::Failure,
                    &format!("The item {SHORT} needs a look"),
                )
                .desc("The check didn't reach it this time.")
                .repo("demo")
                .detail(&[&not_reached])
                .group(counted(&[ROOT])),
            ],
        ),
        (
            "two targets with no ID, and main",
            true,
            vec![
                found(target(Disposition::Dirty), None, None),
                main_target(Disposition::Conflicted),
                found(target(Disposition::Dirty), None, Some(TargetKind::Ticket)),
            ],
            vec![
                want(
                    key(Target::Unnamed(0)),
                    Kind::Failure,
                    "An item needs a look",
                )
                .desc("It has changes on this computer that aren't saved yet.")
                .repo("demo")
                .detail(&[&dirty])
                .group(counted(&[ROOT])),
                want(
                    key(Target::Main),
                    Kind::Failure,
                    "trunk in demo needs a look",
                )
                .desc("It has a conflict to resolve.")
                .repo("demo")
                .detail(&[&format!(
                    "Conflicted: {}",
                    guidance(PollDisposition::Conflicted)
                )])
                .group(counted(&[ROOT])),
                want(
                    key(Target::Unnamed(1)),
                    Kind::Failure,
                    "An item needs a look",
                )
                .desc("It has changes on this computer that aren't saved yet.")
                .repo("demo")
                .detail(&[&dirty])
                .group(counted(&[ROOT])),
            ],
        ),
    ];
    for (name, titled, problems, wanted) in cases {
        let mut world = World::new();
        world.titled = titled;
        world.repositories[0].unshared = Unshared {
            items: Vec::new(),
            problems,
            as_of: None,
        };
        assert_rows(&world.rows(), &wanted, &format!("S5 {name}"));
    }
}

/// S6: a reminder for each unshared item, main included, never counted; its
/// Share… is disabled while the item's share runs or while it is locked, and
/// main's is "Share trunk", the
/// fixture's primary branch.
pub(super) fn unshared() {
    let key = |target| RowKey::Unshared {
        root: ROOT.to_owned(),
        target,
    };
    let share = |kind: AuthoringKind| Act::Share {
        root: ROOT.to_owned(),
        item: Some((kind, id())),
    };
    let ahead = format!("Not shared yet: {}", "Local ahead");
    let unpublished = "Not shared yet: Unpublished";
    let ticket = AuthoringKind::Ticket;
    let base = |title: &str| {
        want(key(Target::Item(id())), Kind::ToShare, title)
            .repo("demo")
            .group(quiet(&[ROOT]))
    };
    let ready = |title: &str, detail: &str| {
        base(title)
            .button(share(ticket), "Share…", true)
            .detail(&[detail])
            .item(ticket)
    };
    let main_share = Act::Share {
        root: ROOT.to_owned(),
        item: None,
    };
    let cases: Vec<Reminder> = vec![
        (
            "ready",
            true,
            vec![target(Disposition::LocalAhead)],
            vec![(Target::Item(id()), ShareState::Ready)],
            vec![ready("“Plan” isn't shared yet", &ahead)],
        ),
        (
            "no share state means ready",
            true,
            vec![target(Disposition::Unpublished)],
            vec![],
            vec![ready("“Plan” isn't shared yet", unpublished)],
        ),
        (
            "untitled, diverged",
            false,
            vec![target(Disposition::Diverged)],
            vec![],
            vec![ready(
                &format!("The ticket {SHORT} isn't shared yet"),
                "Not shared yet: Diverged",
            )],
        ),
        (
            "its share runs",
            true,
            vec![target(Disposition::LocalAhead)],
            vec![(Target::Item(id()), ShareState::Sharing)],
            vec![
                base("“Plan” isn't shared yet")
                    .button(share(ticket), "Sharing…", false)
                    .detail(&[&ahead])
                    .item(ticket),
            ],
        ),
        (
            "locked",
            true,
            vec![target(Disposition::LocalAhead)],
            vec![(
                Target::Item(id()),
                ShareState::Locked("Its close is not finished.".to_owned()),
            )],
            vec![
                base("“Plan” isn't shared yet")
                    .button(share(ticket), "Share…", false)
                    .detail(&[&ahead, "Its close is not finished."])
                    .item(ticket),
            ],
        ),
        (
            "main",
            true,
            vec![main_target(Disposition::LocalAhead)],
            vec![],
            vec![
                want(
                    key(Target::Main),
                    Kind::ToShare,
                    "trunk in demo isn't shared yet",
                )
                .repo("demo")
                .button(main_share.clone(), "Share trunk", true)
                .detail(&[&ahead])
                .group(quiet(&[ROOT])),
            ],
        ),
        (
            "main, its share runs",
            true,
            vec![main_target(Disposition::LocalAhead)],
            vec![(Target::Main, ShareState::Sharing)],
            vec![
                want(
                    key(Target::Main),
                    Kind::ToShare,
                    "trunk in demo isn't shared yet",
                )
                .repo("demo")
                .button(main_share, "Sharing…", false)
                .detail(&[&ahead])
                .group(quiet(&[ROOT])),
            ],
        ),
        (
            "no kind, and no ID",
            true,
            vec![
                found(target(Disposition::LocalAhead), Some(id()), None),
                found(target(Disposition::LocalAhead), None, None),
            ],
            vec![],
            vec![
                base(&format!("The item {SHORT} isn't shared yet")).detail(&[&ahead]),
                want(
                    key(Target::Unnamed(0)),
                    Kind::ToShare,
                    "An item isn't shared yet",
                )
                .repo("demo")
                .detail(&[&ahead])
                .group(quiet(&[ROOT])),
            ],
        ),
    ];
    for (name, titled, items, sharing, wanted) in cases {
        let mut world = World::new();
        world.titled = titled;
        world.repositories[0].unshared = Unshared {
            items,
            problems: Vec::new(),
            as_of: None,
        };
        world.repositories[0].sharing = sharing.into_iter().collect();
        assert_rows(&world.rows(), &wanted, &format!("S6 {name}"));
    }
}

/// S7b's key for the offer of `item`.
fn cleanup_key(item: ItemId) -> RowKey {
    RowKey::CleanupOffer {
        root: ROOT.to_owned(),
        item,
    }
}

/// The poll `world`'s schedule heard, applied now: each target reported with
/// its disposition.
fn reported(world: &mut World, targets: Vec<AttemptTarget>) {
    world.schedule_root(ROOT);
    let attempt = PollAttempt {
        root: ROOT.to_owned(),
        operation: manyhands::repository::OperationId::new(),
        answer: Answer::Completed,
        completed_at: Some(world.utc()),
        next_eligible_at: None,
        targets,
        index_pending: false,
    };
    world
        .schedule
        .after(&world.clock.now(), &attempt)
        .expect("a scheduled repository");
    offered_by_the_schedule(world);
}

/// The Workspace hands Activity what the schedule offers.
fn offered_by_the_schedule(world: &mut World) {
    world.repositories[0].cleanup_offers = world.schedule.cleanup_offers(&ROOT.to_owned());
}

/// K149 (Part I item 2): a completed attempt's `merged` ticket and document
/// and its `unheld` ticket are each offered, with the words that name why and
/// the button that opens Task 11's dialog; the words follow the primary
/// branch and the shared copy's name where they are known.
#[test]
fn cleanup_offer_words() {
    use manyhands::repository::AuthoringKind;

    let (ticket, document, held) = (
        id(),
        ItemId::generate(),
        "01ARZ3NDEKTSV4RRFFQ69G5FH1".parse::<ItemId>().unwrap(),
    );
    let tagged = |id: &ItemId, disposition, kind| AttemptTarget {
        item_id: Some(id.clone()),
        kind: Some(kind),
        disposition,
        main: false,
    };
    // (case, titled, the shared copy's name, the row's title, its tooltip
    // line, its button, what the poll said)
    let cases = [
        (
            "titled, on origin",
            true,
            Some("origin"),
            "\u{201c}Plan\u{201d} is merged into trunk, but its branch is still on origin"
                .to_owned(),
            "Merged: It is merged into trunk, but its branch is still on origin.",
            "Clean up\u{2026}",
            Disposition::Merged,
        ),
        (
            "untitled, no shared copy named",
            false,
            None,
            format!(
                "The ticket {SHORT} is merged into trunk, but its branch is still on the shared copy"
            ),
            "Merged: It is merged into trunk, but its branch is still on the shared copy.",
            "Clean up\u{2026}",
            Disposition::Merged,
        ),
        (
            "unheld",
            true,
            Some("origin"),
            "\u{201c}Plan\u{201d} is closed, but its branch has changes trunk doesn't have"
                .to_owned(),
            "Unheld: It is closed, but its branch has changes trunk doesn't have.",
            "Review and clean up\u{2026}",
            Disposition::Unheld,
        ),
    ];
    for (name, titled, remote, title, detail, label, disposition) in cases {
        let mut world = World::new();
        world.titled = titled;
        reported(
            &mut world,
            vec![tagged(&ticket, disposition, TargetKind::Ticket)],
        );
        world.repositories[0].remote = remote.map(str::to_owned);
        world.pending(ROOT, Vec::new());
        assert_rows(
            &cleanup_rows(&world),
            &[want(cleanup_key(ticket.clone()), Kind::Info, &title)
                .repo("demo")
                .button(
                    Act::Cleanup {
                        root: ROOT.to_owned(),
                        kind: TargetKind::Ticket,
                        item: ticket.clone(),
                    },
                    label,
                    true,
                )
                .detail(&[detail])
                .item(AuthoringKind::Ticket)
                .group(quiet(&[ROOT]))],
            &format!("K149 {name}"),
        );
    }

    // A document is offered Clean up…, in the poll's order after a ticket.
    let mut world = World::new();
    reported(
        &mut world,
        vec![
            tagged(&ticket, Disposition::Merged, TargetKind::Ticket),
            tagged(&document, Disposition::Merged, TargetKind::Document),
            tagged(&held, Disposition::Unheld, TargetKind::Ticket),
        ],
    );
    world.pending(ROOT, Vec::new());
    let rows = cleanup_rows(&world);
    let said: Vec<(RowKey, String, Option<String>)> = rows
        .iter()
        .map(|row| {
            (
                row.key.clone(),
                row.title.clone(),
                row.button.as_ref().map(|offer| offer.label.clone()),
            )
        })
        .collect();
    assert_eq!(
        said,
        vec![
            (
                cleanup_key(ticket.clone()),
                "\u{201c}Plan\u{201d} is merged into trunk, but its branch is still on the shared copy"
                    .to_owned(),
                Some("Clean up\u{2026}".to_owned())
            ),
            (
                cleanup_key(document.clone()),
                "\u{201c}Plan\u{201d} is merged into trunk, but its branch is still on the shared copy"
                    .to_owned(),
                Some("Clean up\u{2026}".to_owned())
            ),
            (
                cleanup_key(held.clone()),
                "\u{201c}Plan\u{201d} is closed, but its branch has changes trunk doesn't have"
                    .to_owned(),
                Some("Review and clean up\u{2026}".to_owned())
            ),
        ],
        "K149 a ticket, a document and an unheld ticket"
    );
}

/// The Clean up… rows `world` makes.
fn cleanup_rows(world: &World) -> Vec<crate::desktop::model::activity::rows::Derived> {
    world
        .rows()
        .into_iter()
        .filter(|row| matches!(row.key, RowKey::CleanupOffer { .. }))
        .collect()
}

/// K150, LP6 (R-43): an item the poll reported `merged` is not offered Clean
/// up… while a lifecycle row is listed for it (with an operation ID or
/// without one), while its repository's rows were never read or the last
/// read failed, while a retirement of it is offered, queued, running or
/// marked, once a request of this process asked something of it since the
/// attempt (a cleanup or retirement, a save, a checkpoint, a comment, a move,
/// a synchronization: the schedule's `touched`, which the scheduler's own
/// test feeds from each kind of request), and once a list read shows it
/// changed after the attempt completed. Each is its own row, judged at once.
#[test]
fn cleanup_offers_leave_out_what_lp6_names() {
    use crate::desktop::services::{ReadFailure, ReadResult};
    use manyhands::{
        repository::{OperationAction, OperationFamily},
        results::ResultCode,
    };

    /// A world with the ticket reported `merged` by a completed attempt, its
    /// repository's rows read (empty) unless `unread`, then `setup`.
    fn world_with(unread: bool, setup: impl FnOnce(&mut World)) -> World {
        let mut world = World::new();
        reported(&mut world, vec![target(Disposition::Merged)]);
        if !unread {
            world.pending(ROOT, Vec::new());
        }
        setup(&mut world);
        offered_by_the_schedule(&mut world);
        world
    }
    let at = |world: &World, seconds: i64| world.utc() + time::Duration::seconds(seconds);
    let row = |operation_id: Option<&str>| manyhands::repository::OperationDto {
        operation_id: operation_id.map(str::to_owned),
        item_id: Some(ITEM.to_owned()),
        ..operation(OperationAction::Close, OperationFamily::Local)
    };
    let item = id();
    type Setup<'a> = Box<dyn FnOnce(&mut World) + 'a>;
    // (the row, what holds, whether the offer is made)
    let cases: Vec<(&str, bool, Setup, bool)> = vec![
        ("nothing holds it", false, Box::new(|_| {}), true),
        (
            "a lifecycle row is listed, with an operation ID",
            false,
            Box::new(|world| world.pending(ROOT, vec![row(Some(super::world::OPERATION))])),
            false,
        ),
        (
            "a lifecycle row is listed, with no operation ID",
            false,
            Box::new(|world| world.pending(ROOT, vec![row(None)])),
            false,
        ),
        ("the rows were never read", true, Box::new(|_| {}), false),
        (
            "the last read of the rows failed",
            false,
            Box::new(|world| {
                let stamp = world.operations.load_pending(ROOT.to_owned());
                let failed = ReadResult::Failed(ReadFailure {
                    code: ResultCode::RepositoryNotRegistered,
                    recovery: Vec::new(),
                });
                assert!(world.operations.apply_pending(stamp, failed));
            }),
            false,
        ),
        (
            "a retirement of it is offered",
            false,
            Box::new(|world| {
                world.repositories[0].retire_offers = vec![RetireOffer {
                    kind: TargetKind::Ticket,
                    item: id(),
                }];
            }),
            false,
        ),
        (
            "a retirement of it is queued or running",
            false,
            Box::new(|world| world.repositories[0].retiring = [id()].into_iter().collect()),
            false,
        ),
        (
            "a retirement of it is marked or held by the record",
            false,
            Box::new(|world| {
                world.operations.set_retirement_entries(vec![Entered {
                    root: ROOT.to_owned(),
                    kind: TargetKind::Ticket,
                    item: id(),
                    request: None,
                    operation: None,
                }]);
            }),
            false,
        ),
        (
            "a request of the item was heard since the attempt",
            false,
            Box::new(|world| {
                let heard = at(world, 1);
                world.schedule.touched(&ROOT.to_owned(), id(), heard);
            }),
            false,
        ),
        (
            "a request of another item was heard since",
            false,
            Box::new(|world| {
                let heard = at(world, 1);
                world
                    .schedule
                    .touched(&ROOT.to_owned(), ItemId::generate(), heard);
            }),
            true,
        ),
        (
            "a request of the item was heard before the attempt completed",
            false,
            Box::new(|world| {
                let heard = at(world, -1);
                world.schedule.touched(&ROOT.to_owned(), id(), heard);
            }),
            true,
        ),
        (
            "a list read shows it changed after the attempt completed",
            false,
            Box::new(|world| {
                let changed = at(world, 1);
                world.repositories[0].changed.insert(id(), changed);
            }),
            false,
        ),
        (
            "a list read shows it changed before the attempt completed",
            false,
            Box::new(|world| {
                let changed = at(world, -1);
                world.repositories[0].changed.insert(id(), changed);
            }),
            true,
        ),
    ];
    let mut failures: Vec<String> = Vec::new();
    for (name, unread, setup, offered) in cases {
        let world = world_with(unread, setup);
        let made: Vec<RowKey> = cleanup_rows(&world)
            .into_iter()
            .map(|row| row.key)
            .collect();
        let wanted: Vec<RowKey> = offered
            .then(|| cleanup_key(item.clone()))
            .into_iter()
            .collect();
        if made != wanted {
            failures.push(format!("{name}: made {made:?}, wanted {wanted:?}"));
        }
    }
    // Another repository's rows do not stand for this one's.
    let mut other = world_with(true, |_| {});
    other.pending("/fixture/other", Vec::new());
    offered_by_the_schedule(&mut other);
    if !cleanup_rows(&other).is_empty() {
        failures.push("another repository's read stood for this one's".to_owned());
    }
    assert!(
        failures.is_empty(),
        "K150, LP6's rows that fail:\n{}",
        failures.join("\n")
    );
}
