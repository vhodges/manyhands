use manyhands::{
    repository::{ClosureFilter, ItemContextKind, ProblemDto, ReadinessFilter},
    results::ProblemCode,
};
use time::{Duration, format_description::well_known::Rfc3339};

use super::{
    NO_SHORT_CODE, SegmentCounts, TicketView, WORKED_PREFIX, age_label, derive, filter_values,
    footnote, hint, sole_match, ticket_tooltip, worker_label,
};
use crate::desktop::model::{
    item::{NO_BRANCH, context_kind_label},
    tickets::{DEPENDENCY_CYCLE, FieldChoice, OPEN_DEPENDENCY, SortColumn, TicketQuery, TicketRow},
    unreadable::UnreadableFile,
};

#[path = "ticket_view_tests/fixtures.rs"]
mod fixtures;
use fixtures::{
    ID_A, ID_B, ID_C, ID_D, ID_E, REPO, Spec, a, context, id_of, item, library, needs_repair,
    nonconforming, now, query, sorted, tooltip_row, unreadable_file,
};

struct Case {
    name: &'static str,
    /// Whether the read has landed: `false` is no rows at all.
    read: bool,
    query: TicketQuery,
    ids: &'static [&'static str],
    counts: Option<(usize, usize, usize)>,
    elsewhere: Option<usize>,
    footnote: Option<&'static str>,
    hint: Option<&'static str>,
    /// The closure the query has once built (R-26), when the case is
    /// about that.
    closure: Option<ClosureFilter>,
}

fn case(name: &'static str, query: TicketQuery, ids: &'static [&'static str]) -> Case {
    Case {
        name,
        read: true,
        query,
        ids,
        counts: None,
        elsewhere: None,
        footnote: None,
        hint: None,
        closure: None,
    }
}

const MORE_ELSEWHERE: &str = "1 more ticket matches with other filters.";

/// Part B's derive rules 1 to 8, over the library's six entries.
#[test]
fn derive_filters_counts_and_sorts() {
    let d_ulid = ID_D.to_lowercase();
    let cases = [
        Case {
            counts: Some((4, 1, 5)),
            elsewhere: Some(0),
            footnote: Some(
                "4 open tickets in manyhands \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            ..case(
                "default",
                TicketQuery::default(),
                &["a", "e", "d", "b", "n", "u"],
            )
        },
        Case {
            footnote: Some(
                "1 closed ticket in manyhands \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            ..case(
                "Closed",
                query(ClosureFilter::Closed, None, ""),
                &["c", "n", "u"],
            )
        },
        Case {
            footnote: Some("5 tickets in manyhands \u{b7} 1 needs fixing \u{b7} 1 can't be read"),
            ..case(
                "All",
                query(ClosureFilter::All, None, ""),
                &["a", "e", "d", "c", "b", "n", "u"],
            )
        },
        Case {
            counts: Some((1, 1, 2)),
            elsewhere: Some(1),
            footnote: Some(
                "1 open ticket in manyhands matches \"VH-AAAAA\" \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            hint: Some(MORE_ELSEWHERE),
            ..case(
                "text under Open, pasted with spaces and capitals",
                query(ClosureFilter::Open, None, " VH-AAAAA "),
                &["a", "n", "u"],
            )
        },
        Case {
            elsewhere: Some(0),
            footnote: Some(
                "2 tickets in manyhands match \"VH-AAAAA\" \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            ..case(
                "the same text under All",
                query(ClosureFilter::All, None, " VH-AAAAA "),
                &["a", "c", "n", "u"],
            )
        },
        Case {
            elsewhere: Some(1),
            hint: Some(MORE_ELSEWHERE),
            ..case(
                "the same text under Open and Ready",
                query(
                    ClosureFilter::Open,
                    Some(ReadinessFilter::Ready),
                    " VH-AAAAA ",
                ),
                &["a", "n", "u"],
            )
        },
        case(
            "an ID in lowercase",
            query(ClosureFilter::Open, None, &d_ulid),
            &["d", "n", "u"],
        ),
        Case {
            footnote: Some(
                "0 open tickets in manyhands match \"zzz\" \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            ..case(
                "text nothing matches keeps the nonconforming entry",
                query(ClosureFilter::Open, None, "zzz"),
                &["n", "u"],
            )
        },
        Case {
            elsewhere: Some(3),
            hint: Some("3 more tickets match with other filters."),
            ..case(
                "text under Closed matches three open tickets elsewhere",
                query(ClosureFilter::Closed, None, "vh-"),
                &["c", "n", "u"],
            )
        },
        Case {
            counts: Some((4, 1, 5)),
            footnote: Some(
                "3 ready tickets in manyhands \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            ..case(
                "Ready",
                query(ClosureFilter::Open, Some(ReadinessFilter::Ready), ""),
                &["a", "e", "d", "n", "u"],
            )
        },
        Case {
            counts: Some((4, 1, 5)),
            footnote: Some(
                "1 blocked ticket in manyhands \u{b7} 1 needs fixing \u{b7} 1 can't be read",
            ),
            ..case(
                "Blocked",
                query(ClosureFilter::Open, Some(ReadinessFilter::Blocked), ""),
                &["b", "n", "u"],
            )
        },
        Case {
            closure: Some(ClosureFilter::Open),
            ..case(
                "Ready chosen while Closed chooses Open",
                TicketQuery::default()
                    .with_closure(ClosureFilter::Closed)
                    .with_readiness(Some(ReadinessFilter::Ready)),
                &["a", "e", "d", "n", "u"],
            )
        },
        Case {
            closure: Some(ClosureFilter::Closed),
            ..case(
                "Closed chosen after Ready sets Any readiness",
                TicketQuery::default()
                    .with_readiness(Some(ReadinessFilter::Ready))
                    .with_closure(ClosureFilter::Closed),
                &["c", "n", "u"],
            )
        },
        case(
            "Title ascending",
            sorted(SortColumn::Title, true),
            &["a", "e", "b", "d", "n", "u"],
        ),
        case(
            "Title descending",
            sorted(SortColumn::Title, false),
            &["d", "b", "e", "a", "n", "u"],
        ),
        case(
            "Status ascending",
            sorted(SortColumn::Status, true),
            &["e", "a", "d", "b", "n", "u"],
        ),
        case(
            "Status descending",
            sorted(SortColumn::Status, false),
            &["d", "a", "e", "b", "n", "u"],
        ),
        case(
            "Code ascending",
            sorted(SortColumn::Code, true),
            &["a", "b", "e", "d", "n", "u"],
        ),
        case(
            "Code descending",
            sorted(SortColumn::Code, false),
            &["e", "b", "a", "d", "n", "u"],
        ),
        case(
            "Type ascending",
            sorted(SortColumn::Type, true),
            &["a", "d", "e", "b", "n", "u"],
        ),
        case(
            "Type descending",
            sorted(SortColumn::Type, false),
            &["b", "e", "d", "a", "n", "u"],
        ),
        case(
            "Updated descending",
            sorted(SortColumn::Updated, false),
            &["d", "e", "a", "b", "n", "u"],
        ),
        Case {
            read: false,
            counts: None,
            ..case("no rows", TicketQuery::default(), &[])
        },
    ];

    let rows = library();
    for case in cases {
        let name = case.name;
        if let Some(closure) = case.closure {
            assert_eq!(case.query.closure, closure, "{name}: the closure chosen");
        }
        let view = derive(case.read.then_some(rows.as_slice()), &case.query);
        let ids: Vec<_> = view.rows.iter().map(id_of).collect();
        assert_eq!(ids, case.ids, "{name}: the rows, in order");
        assert_eq!(view.listed, case.ids.len(), "{name}: listed");
        assert_eq!(
            view.shown,
            case.ids.len().saturating_sub(2),
            "{name}: shown"
        );
        if let Some((open, closed, all)) = case.counts {
            assert_eq!(
                view.counts,
                Some(SegmentCounts { open, closed, all }),
                "{name}: counts"
            );
        }
        if let Some(elsewhere) = case.elsewhere {
            assert_eq!(view.elsewhere, elsewhere, "{name}: elsewhere");
        }
        assert_eq!(
            hint(&view).as_deref(),
            case.hint,
            "{name}: the hint over the rows"
        );
        if let Some(text) = case.footnote {
            assert_eq!(footnote(&view, &case.query, REPO), text, "{name}: footnote");
        }
        if case.read {
            assert_eq!(view.needs_fixing, 1, "{name}: needs fixing");
            assert_eq!(view.unreadable, 1, "{name}: unreadable");
        } else {
            assert_eq!(view.counts, None, "{name}: nothing to count");
            assert_eq!(
                (view.listed, view.shown, view.elsewhere),
                (0, 0, 0),
                "{name}"
            );
        }
    }
}

/// R-20: whole minutes under an hour, rounded hours under a day, then
/// rounded days; a time after `now` is `0m`; a time that cannot be read,
/// or none, is blank.
#[test]
fn ages_read_as_the_prototype_writes_them() {
    enum At {
        Seconds(i64),
        Minutes(i64),
        Hours(i64),
        Days(i64),
        FromNow(i64),
        Text(Option<&'static str>),
    }
    for (at, label) in [
        (At::Seconds(30), "0m"),
        (At::Minutes(59), "59m"),
        (At::Minutes(60), "1h"),
        (At::Minutes(89), "1h"),
        (At::Minutes(90), "2h"),
        (At::Hours(23), "23h"),
        (At::Hours(24), "1d"),
        (At::Hours(36), "2d"),
        (At::Days(400), "400d"),
        (At::FromNow(300), "0m"),
        (At::Text(None), ""),
        (At::Text(Some("garbage")), ""),
    ] {
        let changed_at = match at {
            At::Seconds(seconds) => Some(now() - Duration::seconds(seconds)),
            At::Minutes(minutes) => Some(now() - Duration::minutes(minutes)),
            At::Hours(hours) => Some(now() - Duration::hours(hours)),
            At::Days(days) => Some(now() - Duration::days(days)),
            At::FromNow(seconds) => Some(now() + Duration::seconds(seconds)),
            At::Text(_) => None,
        };
        let text = match (&at, changed_at) {
            (At::Text(text), _) => text.map(str::to_owned),
            (_, Some(time)) => Some(time.format(&Rfc3339).unwrap()),
            (_, None) => None,
        };
        assert_eq!(age_label(text.as_deref(), now()), label, "{text:?}");
    }
}

/// R-14, decisions 4, 8 and 9: the ID, the context and the reasons are in
/// the tooltip, in that order, each only when it applies.
#[test]
fn tooltips_carry_the_id_context_and_reasons() {
    let primary = context(ItemContextKind::Primary, Some("main"), "/repo");
    let primary_label = context_kind_label(ItemContextKind::Primary);
    let primary_git = "Git: branch main \u{b7} worktree /repo".to_owned();
    let id = |id: &str| format!("ID {id}");
    let uncoded = Spec { slug: None, ..a() };
    let active_worktree = "/repo/.manyhands/worktrees/X";
    let waits = format!("{OPEN_DEPENDENCY}: vh-aaaaa Dock layout");
    let cycle = format!("{DEPENDENCY_CYCLE}: vh-aaaaa, vh-bbbbb");
    let closed = Spec {
        closed: true,
        ..a()
    };

    let mut broken = nonconforming();
    broken.context = primary.clone();
    let cases: Vec<(&str, TicketRow, Vec<String>)> = vec![
        (
            "a coded row on the primary copy",
            tooltip_row(&a(), primary.clone(), &[]),
            vec![
                format!("vh-aaaaa \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                primary_label.to_owned(),
                primary_git.clone(),
            ],
        ),
        (
            "a row with no code",
            tooltip_row(&uncoded, primary.clone(), &[]),
            vec![
                format!("{NO_SHORT_CODE} \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                primary_label.to_owned(),
                primary_git.clone(),
            ],
        ),
        (
            "an active item worktree",
            tooltip_row(
                &a(),
                context(
                    ItemContextKind::Active,
                    Some("manyhands/ticket/X"),
                    active_worktree,
                ),
                &[],
            ),
            vec![
                format!("vh-aaaaa \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                context_kind_label(ItemContextKind::Active).to_owned(),
                format!("Git: branch manyhands/ticket/X \u{b7} worktree {active_worktree}"),
            ],
        ),
        (
            "unverified with no branch",
            tooltip_row(
                &a(),
                context(ItemContextKind::Unverified, None, "/repo"),
                &[],
            ),
            vec![
                format!("vh-aaaaa \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                context_kind_label(ItemContextKind::Unverified).to_owned(),
                format!("Git: {NO_BRANCH} \u{b7} worktree /repo"),
            ],
        ),
        (
            "blocked by an open ticket",
            tooltip_row(&a(), primary.clone(), &[&waits]),
            vec![
                format!("vh-aaaaa \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                primary_label.to_owned(),
                primary_git.clone(),
                waits.clone(),
            ],
        ),
        (
            "blocked on a dependency cycle",
            tooltip_row(&a(), primary.clone(), &[&waits, &cycle]),
            vec![
                format!("vh-aaaaa \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                primary_label.to_owned(),
                primary_git.clone(),
                waits,
                cycle,
            ],
        ),
        (
            "a nonconforming entry",
            broken,
            vec![format!(
                "Needs fixing: {} Open it to fix.",
                ProblemCode::MalformedFrontMatter.guidance()
            )],
        ),
        (
            "an unreadable file in an item worktree",
            TicketRow::unreadable(&unreadable_file()),
            vec![
                format!(
                    "Can't be read: {}",
                    ProblemCode::SourceUnreadable.guidance()
                ),
                ".manyhands/tickets/U/ticket.md".to_owned(),
                "Git: worktree /repo/.manyhands/worktrees/U".to_owned(),
            ],
        ),
        (
            "an unreadable file in the primary worktree has no Git line",
            TicketRow::unreadable(&UnreadableFile {
                worktree: "/repo".to_owned(),
                primary: true,
                ..unreadable_file()
            }),
            vec![
                format!(
                    "Can't be read: {}",
                    ProblemCode::SourceUnreadable.guidance()
                ),
                ".manyhands/tickets/U/ticket.md".to_owned(),
            ],
        ),
        (
            "a closed ticket",
            tooltip_row(&closed, primary, &[]),
            vec![
                format!("vh-aaaaa \u{b7} {REPO}"),
                id(ID_A),
                "Type cycle".to_owned(),
                primary_label.to_owned(),
                primary_git,
                "Closed".to_owned(),
            ],
        ),
    ];
    for (name, row, lines) in cases {
        assert_eq!(ticket_tooltip(&row, REPO), lines, "{name}");
    }
}

/// What needs attention is counted after the tickets shown, with its own
/// verb: "1 needs fixing", "{k} need fixing", "{k} can't be read".
#[test]
fn the_footnote_counts_what_needs_attention() {
    for (shown, needs_fixing, unreadable, line) in [
        (
            2,
            2,
            1,
            "2 open tickets in manyhands \u{b7} 2 need fixing \u{b7} 1 can't be read",
        ),
        (
            1,
            1,
            2,
            "1 open ticket in manyhands \u{b7} 1 needs fixing \u{b7} 2 can't be read",
        ),
        (
            0,
            0,
            3,
            "0 open tickets in manyhands \u{b7} 3 can't be read",
        ),
        (3, 0, 0, "3 open tickets in manyhands"),
    ] {
        let view = TicketView {
            shown,
            needs_fixing,
            unreadable,
            ..TicketView::default()
        };
        assert_eq!(footnote(&view, &TicketQuery::default(), REPO), line);
    }

    // Counted by `derive` too: two unreadable files are two, not one.
    let mut rows = library();
    rows.push(TicketRow::unreadable(&UnreadableFile {
        path: ".manyhands/tickets/V/ticket.md".to_owned(),
        ..unreadable_file()
    }));
    let view = derive(Some(&rows), &TicketQuery::default());
    assert_eq!(view.unreadable, 2);
    assert_eq!(
        footnote(&view, &TicketQuery::default(), REPO),
        "4 open tickets in manyhands \u{b7} 1 needs fixing \u{b7} 2 can't be read"
    );
}

/// P9: Enter opens the one conforming ticket the text matches, whatever the
/// lifecycle and readiness, even one a filter hides; blank text, no match
/// and several matches open nothing. The text is read as the filter reads
/// it: trimmed, any case, a code, a title or a whole ID.
#[test]
fn a_sole_match_is_the_one_conforming_ticket_the_text_matches() {
    let rows = library();
    let d_ulid = ID_D.to_lowercase();
    for (text, wanted) in [
        ("vh-bbbbb", Some("b")),
        (" VH-EEEEE ", Some("e")),
        ("old dock", Some("c")),
        ("ZETA", Some("d")),
        (d_ulid.as_str(), Some("d")),
        ("", None),
        (" \t ", None),
        ("vh-aaaaa", None),
        ("dock", None),
        ("zzz", None),
    ] {
        assert_eq!(
            sole_match(&rows, text).map(id_of),
            wanted,
            "{text:?} among the six entries"
        );
    }
    // The nonconforming entry matches nothing, so it never makes a second.
    assert_eq!(sole_match(&rows[5..], "vh-bbbbb"), None);
}

const ADA: &str = "Ada Lovelace <ada@example.invalid>";
const BO: &str = "Bo Peep <bo@example.invalid>";

/// A conforming ticket with the fields the library read: `None` is a field
/// the file does not have, or one the library read as absent because its
/// value is invalid, which then also carries the problem it reported.
fn field_row(
    spec: Spec,
    queue: Option<&str>,
    assignee: Option<&str>,
    problems: &[ProblemCode],
) -> TicketRow {
    let mut item = item(&spec);
    item.fields.queue = queue.map(str::to_owned);
    item.fields.assignee = assignee.map(str::to_owned);
    item.problems = problems
        .iter()
        .map(|code| ProblemDto {
            code: *code,
            path: None,
            target_id: None,
            reason: None,
        })
        .collect();
    TicketRow::from_item(&item)
}

/// Five tickets, newest first, then a nonconforming entry and an
/// unreadable file. `a` and `c` share the queue `alpha`, `a` and `d` the
/// assignee Ada, and `e` has an invalid queue and an invalid assignee,
/// which read as none.
fn field_library() -> Vec<TicketRow> {
    let spec = |id, title, minutes_old, closed| Spec {
        id,
        slug: None,
        title,
        closed,
        status: if closed { "done" } else { "open" },
        minutes_old: Some(minutes_old),
        ..a()
    };
    let mut rows = vec![
        field_row(
            spec(ID_A, "dock a", 10, false),
            Some("alpha"),
            Some(ADA),
            &[],
        ),
        field_row(spec(ID_B, "dock b", 20, false), Some("beta"), Some(BO), &[]),
        field_row(spec(ID_C, "dock c", 30, true), Some("alpha"), None, &[]),
        field_row(spec(ID_D, "dock d", 40, false), None, Some(ADA), &[]),
        field_row(
            spec(ID_E, "echo", 50, false),
            None,
            None,
            &[ProblemCode::InvalidQueue, ProblemCode::InvalidAssignee],
        ),
    ];
    rows.push(nonconforming());
    rows.push(TicketRow::unreadable(&unreadable_file()));
    rows
}

/// Part F: a queue or an assignee choice acts as readiness does. `Value`
/// lists the tickets with exactly that value, `Absent` those without one,
/// an invalid one included; the nonconforming entry and the unreadable file
/// are always listed; the segments count the text's matches whatever the
/// choice, and `elsewhere` counts the text's matches a choice leaves out.
#[test]
fn queue_and_assignee_choices_filter_the_list() {
    let value = |text: &str| FieldChoice::Value(text.to_owned());
    let rows = field_library();
    // Every case lists all lifecycles but the one that says otherwise.
    let all = |queue: FieldChoice, assignee: FieldChoice, text: &str| TicketQuery {
        closure: ClosureFilter::All,
        queue,
        assignee,
        text: text.to_owned(),
        ..TicketQuery::default()
    };
    for (name, query, ids, counts, elsewhere) in [
        (
            "no choice",
            all(FieldChoice::Any, FieldChoice::Any, ""),
            &["a", "b", "c", "d", "e", "n", "u"][..],
            (4, 1, 5),
            0,
        ),
        (
            "a queue",
            all(value("alpha"), FieldChoice::Any, ""),
            &["a", "c", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "a queue, compared exactly",
            all(value("Alpha"), FieldChoice::Any, ""),
            &["n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "no queue, the invalid one included",
            all(FieldChoice::Absent, FieldChoice::Any, ""),
            &["d", "e", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "an assignee, by the whole identity",
            all(FieldChoice::Any, value(ADA), ""),
            &["a", "d", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "an assignee's name alone is not the identity",
            all(FieldChoice::Any, value("Ada Lovelace"), ""),
            &["n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "unassigned, the invalid one included",
            all(FieldChoice::Any, FieldChoice::Absent, ""),
            &["c", "e", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "both choices",
            all(value("alpha"), value(ADA), ""),
            &["a", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "a queue and unassigned",
            all(value("alpha"), FieldChoice::Absent, ""),
            &["c", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "a queue under Open",
            TicketQuery {
                queue: value("alpha"),
                ..TicketQuery::default()
            },
            &["a", "n", "u"],
            (4, 1, 5),
            0,
        ),
        (
            "text and a queue: the others the text matches are elsewhere",
            all(value("beta"), FieldChoice::Any, "dock"),
            &["b", "n", "u"],
            (3, 1, 4),
            3,
        ),
        (
            "text and an assignee",
            all(FieldChoice::Any, FieldChoice::Absent, "dock"),
            &["c", "n", "u"],
            (3, 1, 4),
            3,
        ),
        (
            "text no ticket with the choice matches",
            all(value("gamma"), FieldChoice::Any, "dock"),
            &["n", "u"],
            (3, 1, 4),
            4,
        ),
    ] {
        let view = derive(Some(&rows), &query);
        let listed: Vec<_> = view.rows.iter().map(id_of).collect();
        assert_eq!(listed, ids, "{name}: the rows");
        assert_eq!(
            view.counts,
            Some(SegmentCounts {
                open: counts.0,
                closed: counts.1,
                all: counts.2
            }),
            "{name}: the segments ignore the choices"
        );
        assert_eq!(view.elsewhere, elsewhere, "{name}: elsewhere");
        assert_eq!(view.shown, ids.len() - 2, "{name}: shown");
    }
}

/// The menus offer every loaded conforming ticket's values, whatever its
/// lifecycle, once each and sorted; a chosen value no ticket has is kept so
/// it can be unchosen; and a nonconforming entry offers nothing.
#[test]
fn filter_values_are_every_tickets_values_and_the_choice() {
    let mut rows = field_library();
    // The nonconforming entry and the unreadable file offer no value even
    // when their fields say one.
    for row in rows.iter_mut().filter(|row| row.id.is_none()) {
        row.queue = Some("ghost".to_owned());
        row.assignee = Some("Ghost <ghost@example.invalid>".to_owned());
    }
    fn queue(row: &TicketRow) -> Option<&str> {
        row.queue.as_deref()
    }
    fn assignee(row: &TicketRow) -> Option<&str> {
        row.assignee.as_deref()
    }
    let value = |text: &str| FieldChoice::Value(text.to_owned());
    for (name, values, chosen, wanted) in [
        (
            "queues, with none chosen",
            queue as fn(&TicketRow) -> Option<&str>,
            FieldChoice::Any,
            &["alpha", "beta"][..],
        ),
        (
            "queues, one chosen that a ticket has",
            queue,
            value("beta"),
            &["alpha", "beta"],
        ),
        (
            "queues, one chosen that no ticket has",
            queue,
            value("aardvark"),
            &["aardvark", "alpha", "beta"],
        ),
        (
            "queues, none chosen",
            queue,
            FieldChoice::Absent,
            &["alpha", "beta"],
        ),
        (
            "assignees, from an open and a closed ticket alike",
            assignee,
            FieldChoice::Any,
            &[ADA, BO],
        ),
        (
            "assignees, one chosen that no ticket has",
            assignee,
            value("Zed <zed@example.invalid>"),
            &[ADA, BO, "Zed <zed@example.invalid>"],
        ),
    ] {
        assert_eq!(
            filter_values(Some(&rows), values, &chosen),
            wanted,
            "{name}"
        );
    }
    // The queue only a closed ticket has is still offered.
    let closed_only: Vec<_> = rows
        .iter()
        .filter(|row| id_of(row) == "c")
        .cloned()
        .collect();
    assert_eq!(
        filter_values(Some(&closed_only), queue, &FieldChoice::Any),
        ["alpha"]
    );
    // No read yet: only the choice.
    assert_eq!(
        filter_values(None, queue, &value("alpha")),
        ["alpha"],
        "the choice is kept while there is no read"
    );
    assert!(filter_values(None, queue, &FieldChoice::Any).is_empty());
}

/// A ticket a factory worker holds says who and since when, from the worker
/// record the library read; one with no record says nothing.
#[test]
fn a_row_with_a_worker_record_names_the_worker_and_the_time() {
    let primary = context(ItemContextKind::Primary, Some("main"), "/repo");
    let mut item = item(&a());
    item.fields.worker = Some("Hopper <noreply@manyhands.invalid>".to_owned());
    item.fields.worker_since = Some("2026-12-14T15:13:04Z".to_owned());
    let mut row = TicketRow::from_item(&item);
    row.context = primary.clone();
    assert_eq!(row.worker.as_deref(), item.fields.worker.as_deref());
    assert_eq!(
        worker_label(&row).as_deref(),
        Some("Hopper, since 15:13 UTC")
    );
    assert!(
        ticket_tooltip(&row, REPO).contains(&"Being worked: Hopper, since 15:13 UTC".to_owned())
    );

    row.worker_since = None;
    assert_eq!(worker_label(&row).as_deref(), Some("Hopper"));
    row.worker = None;
    assert_eq!(worker_label(&row), None);
    assert!(
        !ticket_tooltip(&row, REPO)
            .iter()
            .any(|line| line.starts_with(WORKED_PREFIX))
    );
}

/// A ticket only its branch holds whose worktree needs repair is listed
/// under every query, after everything else and by ID, counted on its own,
/// and offers nothing to a filter menu or a text search.
#[test]
fn tickets_that_need_repair_are_a_group_after_the_rest_by_id() {
    let mut rows = library();
    const FIRST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FZ1";
    const SECOND: &str = "01ARZ3NDEKTSV4RRFFQ69G5FZ2";
    rows.push(needs_repair(SECOND));
    rows.push(needs_repair(FIRST));
    for case in [
        query(ClosureFilter::All, None, ""),
        query(ClosureFilter::Open, None, "no ticket has this title"),
    ] {
        let view = derive(Some(&rows), &case);
        let tail: Vec<_> = view.rows.iter().rev().take(2).collect();
        assert_eq!(
            tail.iter()
                .rev()
                .map(|row| row.id.as_ref().unwrap().to_string())
                .collect::<Vec<_>>(),
            [FIRST, SECOND]
        );
        assert!(tail.iter().all(|row| row.needs_repair()));
        assert_eq!(view.needs_repair, 2);
        // Neither a conforming ticket nor counted as one.
        assert_eq!(
            view.shown + view.needs_fixing + view.unreadable + 2,
            view.listed
        );
        assert!(sole_match(&rows, FIRST).is_none());
        let tooltip = ticket_tooltip(tail[0], REPO);
        assert!(tooltip[0].starts_with("Needs repair: .manyhands/worktrees/"));
        assert_eq!(
            footnote(&view, &case, REPO)
                .matches("2 need repair")
                .count(),
            1
        );
    }
    // A menu offers nothing of theirs.
    assert_eq!(
        filter_values(Some(&rows), |row| row.status.as_deref(), &FieldChoice::Any),
        filter_values(
            Some(&library()),
            |row| row.status.as_deref(),
            &FieldChoice::Any
        )
    );
}
