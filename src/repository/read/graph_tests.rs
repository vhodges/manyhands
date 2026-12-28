use git2::Repository;

use super::*;
use crate::{
    repository::{
        Mutation, MutationDataDto, ProposedRelationships, RelationshipWrite, TicketDraft,
        TicketSaveInput,
        basis::{Basis, BasisCheck, check},
        command_index_tests::{
            Fixture, OTHER, SPARE, TICKET, commit, item, ticket_path, ticket_source, write,
        },
        discovery::{ListedContext, listed_context, stat_basis},
    },
    results::ResultCode,
};

/// A ticket of the graph. IDs here are short names: the graph compares
/// them and nothing more.
fn ticket(id: &str, deps: &[&str]) -> TicketNode {
    TicketNode {
        id: id.to_owned(),
        closed: false,
        closing: false,
        parent: None,
        deps: deps.iter().map(|id| (*id).to_owned()).collect(),
    }
}

fn closed(id: &str, deps: &[&str]) -> TicketNode {
    TicketNode {
        closed: true,
        ..ticket(id, deps)
    }
}

/// A ticket only its own worktree holds the closure of.
fn closing(id: &str, deps: &[&str]) -> TicketNode {
    TicketNode {
        closing: true,
        ..ticket(id, deps)
    }
}

fn child(id: &str, parent: &str) -> TicketNode {
    TicketNode {
        parent: Some(parent.to_owned()),
        ..ticket(id, &[])
    }
}

/// A reason or a cycle as its contract string and the IDs it names.
type Named = (&'static str, Vec<String>);

fn graph(nodes: impl IntoIterator<Item = TicketNode>) -> TicketGraph {
    TicketGraph::new(nodes.into_iter().collect())
}

fn names(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

/// A ticket's state and its reasons as `(code, ids)`.
fn readiness(graph: &TicketGraph, id: &str) -> (ReadinessState, Vec<Named>) {
    let readiness = graph.readiness(id).unwrap();
    assert_eq!(Some(readiness.state), graph.readiness_state(id));
    (
        readiness.state,
        readiness
            .reasons
            .into_iter()
            .map(|reason| (reason.code.as_str(), reason.ids))
            .collect(),
    )
}

fn cycles(graph: &TicketGraph) -> Vec<Named> {
    graph
        .cycles()
        .into_iter()
        .map(|cycle| (cycle.kind.as_str(), cycle.ids))
        .collect()
}

/// A tree's lines as `id`, indented by depth, with `*` for a repeated
/// line, `+` for a truncated one and `?` for an unresolved dependency.
fn lines(graph: &TicketGraph, id: &str, upward: bool, limit: Option<u32>) -> Vec<String> {
    let tree = graph.tree(id, upward, limit).unwrap();
    tree.entries
        .iter()
        .map(|entry| {
            format!(
                "{}{}{}{}{}",
                " ".repeat(entry.depth as usize - 1),
                entry.id,
                if entry.repeated { "*" } else { "" },
                if entry.truncated { "+" } else { "" },
                match entry.state {
                    DependencyState::Unresolved => "?",
                    DependencyState::Open | DependencyState::Closed => "",
                    DependencyState::Closing => {
                        panic!("{}: a tree here has no closing ticket", entry.id)
                    }
                },
            )
        })
        .collect()
}

fn unplannable(plan: &Plan<'_>) -> Vec<(String, Vec<Named>)> {
    plan.unplannable
        .iter()
        .map(|(id, reasons)| {
            (
                (*id).to_owned(),
                reasons
                    .iter()
                    .map(|reason| (reason.code.as_str(), reason.ids.clone()))
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn a_ticket_is_ready_when_every_dependency_is_a_closed_ticket() {
    let graph = graph([
        ticket("A", &[]),
        closed("B", &[]),
        closed("C", &["A"]),
        ticket("D", &["B", "C"]),
        ticket("E", &["B", "A", "D"]),
        ticket("F", &["Z", "B", "Y"]),
    ]);

    assert_eq!(readiness(&graph, "A"), (ReadinessState::Ready, vec![]));
    // Closed, though what it depends on is open: neither ready nor blocked.
    assert_eq!(readiness(&graph, "C"), (ReadinessState::Closed, vec![]));
    assert_eq!(readiness(&graph, "D"), (ReadinessState::Ready, vec![]));
    // One reason for each open dependency, in the ticket's own order.
    assert_eq!(
        readiness(&graph, "E"),
        (
            ReadinessState::Blocked,
            vec![
                ("open_dependency", names(&["A"])),
                ("open_dependency", names(&["D"])),
            ]
        )
    );
    // A dependency that is no ticket's blocks.
    assert_eq!(
        readiness(&graph, "F"),
        (
            ReadinessState::Blocked,
            vec![
                ("unresolved_dependency", names(&["Z"])),
                ("unresolved_dependency", names(&["Y"])),
            ]
        )
    );
    assert_eq!(graph.readiness("Z"), None);
    assert_eq!(graph.readiness_state("Z"), None);
    assert!(cycles(&graph).is_empty());
}

#[test]
fn every_open_ticket_on_a_dependency_cycle_is_blocked_and_names_it() {
    let graph = graph([
        ticket("A", &["B"]),
        ticket("B", &["C"]),
        ticket("C", &["A"]),
        // Depends on the cycle and is not on it.
        ticket("D", &["A"]),
    ]);

    let cycle = ("dependency_cycle", names(&["A", "B", "C"]));
    for (id, dependency) in [("A", "B"), ("B", "C"), ("C", "A")] {
        assert_eq!(
            readiness(&graph, id),
            (
                ReadinessState::Blocked,
                vec![("open_dependency", names(&[dependency])), cycle.clone()]
            )
        );
    }
    assert_eq!(
        readiness(&graph, "D"),
        (
            ReadinessState::Blocked,
            vec![("open_dependency", names(&["A"]))]
        )
    );
    assert_eq!(cycles(&graph), [("deps", names(&["A", "B", "C"]))]);
}

#[test]
fn a_closed_dependency_never_blocks_though_the_cycle_through_it_is_still_reported() {
    // The links run in a ring, and C, which is closed, is on it.
    let graph = graph([
        ticket("A", &["B"]),
        ticket("B", &["C"]),
        closed("C", &["A"]),
    ]);

    // B waits only for C, which is closed: it is ready.
    assert_eq!(readiness(&graph, "B"), (ReadinessState::Ready, vec![]));
    // A waits for B and for nothing else: no open ticket waits for itself.
    assert_eq!(
        readiness(&graph, "A"),
        (
            ReadinessState::Blocked,
            vec![("open_dependency", names(&["B"]))]
        )
    );
    assert_eq!(readiness(&graph, "C"), (ReadinessState::Closed, vec![]));
    let plan = graph.plan();
    assert_eq!(plan.batches, [["B"], ["A"]]);
    assert!(plan.unplannable.is_empty());
    assert_eq!(graph.critical_path(), ["B", "A"]);
    // The cycles read looks at every ticket, closed or not, and each
    // ticket on the cycle is told of it by its lowest ID.
    assert_eq!(cycles(&graph), [("deps", names(&["A", "B", "C"]))]);
    for id in ["A", "B", "C"] {
        assert_eq!(graph.dependency_cycle(id), Some("A"), "{id}");
    }
}

/// The tickets the graph says are ready, in ID order.
fn ready(graph: &TicketGraph, ids: &[&str]) -> Vec<String> {
    ids.iter()
        .filter(|id| graph.readiness_state(id) == Some(ReadinessState::Ready))
        .map(|id| (*id).to_owned())
        .collect()
}

#[test]
fn only_a_cycle_among_open_tickets_blocks_and_batch_one_is_the_ready_tickets() {
    let graph = graph([
        // A and B wait for each other; A also waits for C, which is closed
        // and waits for A, so all three are one cycle to the cycles read.
        ticket("A", &["B", "C"]),
        ticket("B", &["A"]),
        closed("C", &["A"]),
        // A closed ticket that depends on itself blocks nothing.
        closed("D", &["D"]),
        ticket("E", &["D"]),
        // Behind the open cycle, and behind a closed ticket that is on one.
        ticket("F", &["A"]),
        ticket("G", &["C", "E"]),
        ticket("H", &[]),
    ]);
    let all = ["A", "B", "C", "D", "E", "F", "G", "H"];

    assert_eq!(
        cycles(&graph),
        [("deps", names(&["A", "B", "C"])), ("deps", names(&["D"]))]
    );
    // The reason names the tickets that wait for each other, and not the
    // closed one.
    assert_eq!(
        readiness(&graph, "A"),
        (
            ReadinessState::Blocked,
            vec![
                ("open_dependency", names(&["B"])),
                ("dependency_cycle", names(&["A", "B"])),
            ]
        )
    );
    assert_eq!(ready(&graph, &all), ["E", "H"]);
    let plan = graph.plan();
    assert_eq!(plan.batches, [vec!["E", "H"], vec!["G"]]);
    assert_eq!(plan.batches[0], ready(&graph, &all));
    assert_eq!(
        unplannable(&plan),
        [
            (
                "A".to_owned(),
                vec![("dependency_cycle", names(&["A", "B"]))]
            ),
            (
                "B".to_owned(),
                vec![("dependency_cycle", names(&["A", "B"]))]
            ),
            (
                "F".to_owned(),
                vec![("unplannable_dependency", names(&["A"]))]
            ),
        ]
    );
    assert_eq!(graph.critical_path(), ["E", "G"]);
    // Every ticket on a cycle is told of it, whether or not it blocks.
    for (id, lowest) in [
        ("A", Some("A")),
        ("B", Some("A")),
        ("C", Some("A")),
        ("D", Some("D")),
        ("E", None),
        ("F", None),
        ("Z", None),
    ] {
        assert_eq!(graph.dependency_cycle(id), lowest, "{id}");
    }
}

#[test]
fn a_ticket_that_depends_on_itself_is_a_cycle_of_one() {
    let graph = graph([ticket("A", &["A"]), ticket("B", &[])]);

    assert_eq!(
        readiness(&graph, "A"),
        (
            ReadinessState::Blocked,
            vec![
                ("open_dependency", names(&["A"])),
                ("dependency_cycle", names(&["A"])),
            ]
        )
    );
    assert_eq!(cycles(&graph), [("deps", names(&["A"]))]);
    assert_eq!(lines(&graph, "A", false, None), ["A*"]);
    assert_eq!(graph.critical_path(), ["B"]);
}

#[test]
fn cycles_that_share_a_ticket_are_one_and_separate_cycles_are_each_reported_once() {
    let graph = graph([
        // Two rings through B.
        ticket("A", &["B"]),
        ticket("B", &["A", "C"]),
        ticket("C", &["B"]),
        // A ring of its own.
        ticket("X", &["Y"]),
        ticket("Y", &["X"]),
        // Reaches both and is on neither.
        ticket("M", &["A", "X"]),
    ]);

    assert_eq!(
        cycles(&graph),
        [
            ("deps", names(&["A", "B", "C"])),
            ("deps", names(&["X", "Y"])),
        ]
    );
    assert_eq!(
        readiness(&graph, "C").1.last().unwrap(),
        &("dependency_cycle", names(&["A", "B", "C"]))
    );
    assert_eq!(
        readiness(&graph, "M"),
        (
            ReadinessState::Blocked,
            vec![
                ("open_dependency", names(&["A"])),
                ("open_dependency", names(&["X"])),
            ]
        )
    );
}

#[test]
fn a_parent_groups_and_never_blocks_and_a_parent_cycle_makes_roots() {
    let graph = graph([
        ticket("P", &[]),
        closed("Q", &[]),
        child("C1", "P"),
        child("C2", "P"),
        // A closed parent with an open child, and a parent that is no ticket.
        child("C3", "Q"),
        child("C4", "Z"),
        // A ring of three, and a ticket under it.
        child("R1", "R2"),
        child("R2", "R3"),
        child("R3", "R1"),
        child("R4", "R1"),
        // A ticket that is its own parent.
        child("S", "S"),
    ]);

    assert_eq!(graph.children("P").unwrap(), ["C1", "C2"]);
    assert_eq!(graph.children("Q").unwrap(), ["C3"]);
    assert_eq!(graph.children("C1").unwrap(), [] as [&str; 0]);
    assert_eq!(graph.children("Z"), None);
    // A ticket on the ring is a root, so it is no ticket's child.
    assert_eq!(graph.children("R1").unwrap(), ["R4"]);
    assert_eq!(graph.children("R2").unwrap(), [] as [&str; 0]);
    assert_eq!(graph.children("S").unwrap(), [] as [&str; 0]);
    for id in ["R1", "R2", "R3", "S"] {
        assert!(graph.on_parent_cycle(id), "{id}");
    }
    for id in ["P", "C1", "C4", "R4", "Z"] {
        assert!(!graph.on_parent_cycle(id), "{id}");
    }
    assert_eq!(
        cycles(&graph),
        [
            ("parent", names(&["R1", "R2", "R3"])),
            ("parent", names(&["S"])),
        ]
    );
    // Every one of them is ready: a parent is not a dependency.
    for id in ["C1", "C3", "C4", "R1", "S"] {
        assert_eq!(readiness(&graph, id).0, ReadinessState::Ready, "{id}");
    }
    assert_eq!(graph.plan().batches.len(), 1);
}

#[test]
fn dependency_cycles_are_listed_before_parent_cycles() {
    let graph = graph([
        TicketNode {
            parent: Some("B".to_owned()),
            ..ticket("A", &[])
        },
        TicketNode {
            parent: Some("A".to_owned()),
            ..ticket("B", &[])
        },
        ticket("X", &["Y"]),
        ticket("Y", &["X"]),
    ]);

    assert_eq!(
        cycles(&graph),
        [("deps", names(&["X", "Y"])), ("parent", names(&["A", "B"]))]
    );
}

#[test]
fn a_tree_expands_each_ticket_once_and_marks_every_other_line_repeated() {
    // A diamond: A needs B and C, and both need D, which needs E and an
    // ID that is no ticket's.
    let graph = graph([
        ticket("A", &["C", "B"]),
        ticket("B", &["D"]),
        ticket("C", &["D"]),
        closed("D", &["Z", "E"]),
        ticket("E", &[]),
    ]);

    // Neighbors in ID order whatever the ticket's own order.
    assert_eq!(
        lines(&graph, "A", false, None),
        ["B", " D", "  E", "  Z?", "C", " D*"]
    );
    assert_eq!(
        lines(&graph, "E", true, None),
        ["D", " B", "  A", " C", "  A*"]
    );
    assert_eq!(lines(&graph, "E", false, None), [] as [&str; 0]);
    assert_eq!(lines(&graph, "A", true, None), [] as [&str; 0]);
    assert!(graph.tree("Z", false, None).is_none());
    let tree = graph.tree("A", false, None).unwrap();
    assert!(!tree.truncated);
    assert_eq!(tree.entries[1].state, DependencyState::Closed);
    assert_eq!(tree.entries[0].state, DependencyState::Open);
}

#[test]
fn a_tree_through_a_cycle_ends() {
    let graph = graph([
        ticket("A", &["B"]),
        ticket("B", &["C"]),
        ticket("C", &["A", "B"]),
    ]);

    assert_eq!(lines(&graph, "A", false, None), ["B", " C", "  A*", "  B*"]);
    assert_eq!(lines(&graph, "A", true, None), ["C", " B", "  A*", "  C*"]);
}

#[test]
fn a_ticket_is_expanded_where_it_is_nearest_so_a_limit_hides_nothing_within_it() {
    // D is three steps from A through B and C, and one step directly.
    let graph = graph([
        ticket("A", &["B", "D"]),
        ticket("B", &["C"]),
        ticket("C", &["D"]),
        ticket("D", &["E"]),
        ticket("E", &["F"]),
        ticket("F", &[]),
    ]);

    // The far line for D comes first and is the repeated one.
    assert_eq!(
        lines(&graph, "A", false, None),
        ["B", " C", "  D*", "D", " E", "  F"]
    );
    // Each limited tree is the unlimited one cut off at the limit.
    assert_eq!(
        lines(&graph, "A", false, Some(3)),
        ["B", " C", "  D*", "D", " E", "  F"]
    );
    assert_eq!(lines(&graph, "A", false, Some(2)), ["B", " C+", "D", " E+"]);
    assert_eq!(lines(&graph, "A", false, Some(1)), ["B+", "D+"]);
    let none = graph.tree("A", false, Some(0)).unwrap();
    assert!(none.truncated && none.entries.is_empty());
    // Nothing is cut where nothing is beyond the limit.
    let leaf = graph.tree("F", false, Some(0)).unwrap();
    assert!(!leaf.truncated && leaf.entries.is_empty());
    assert_eq!(lines(&graph, "E", false, Some(1)), ["F"]);
    assert_eq!(lines(&graph, "F", true, Some(2)), ["E", " D+"]);
}

#[test]
fn an_unresolved_dependency_is_a_line_wherever_it_is_named() {
    let graph = graph([ticket("A", &["B", "Z"]), ticket("B", &["Z"])]);

    assert_eq!(lines(&graph, "A", false, None), ["B", " Z*?", "Z?"]);
    assert_eq!(lines(&graph, "A", false, Some(1)), ["B+", "Z?"]);
}

#[test]
fn a_plan_puts_each_ticket_after_all_its_open_dependencies() {
    // A chain.
    let chain = graph([ticket("A", &[]), ticket("B", &["A"]), ticket("C", &["B"])]);
    assert_eq!(chain.plan().batches, [["A"], ["B"], ["C"]]);
    assert!(chain.plan().unplannable.is_empty());
    assert_eq!(chain.critical_path(), ["A", "B", "C"]);

    // A fan-out: one ticket that three wait for.
    let fan_out = graph([
        ticket("A", &[]),
        ticket("D", &["A"]),
        ticket("C", &["A"]),
        ticket("B", &["A"]),
    ]);
    assert_eq!(fan_out.plan().batches, [vec!["A"], vec!["B", "C", "D"]]);

    // A fan-in: one ticket that waits for three, one of them behind another.
    let fan_in = graph([
        ticket("A", &[]),
        ticket("B", &[]),
        ticket("C", &["B"]),
        ticket("D", &["A", "B", "C"]),
    ]);
    assert_eq!(
        fan_in.plan().batches,
        [vec!["A", "B"], vec!["C"], vec!["D"]]
    );
    assert_eq!(fan_in.critical_path(), ["B", "C", "D"]);

    // A closed dependency is done, and a closed ticket is in no batch.
    let partly_done = graph([
        closed("A", &[]),
        ticket("B", &["A"]),
        closed("C", &["B"]),
        ticket("D", &["C", "B"]),
    ]);
    assert_eq!(partly_done.plan().batches, [["B"], ["D"]]);
    assert_eq!(partly_done.critical_path(), ["B", "D"]);

    let empty = graph([]);
    assert!(empty.plan().batches.is_empty() && empty.plan().unplannable.is_empty());
    assert!(empty.critical_path().is_empty());
    assert!(cycles(&empty).is_empty());
}

#[test]
fn a_closing_ticket_is_open_to_its_dependents_and_left_out_of_the_queries() {
    let graph = graph([
        closing("A", &[]),
        ticket("B", &["A"]),
        ticket("C", &["B"]),
        // Waits for an ID no ticket has.
        closing("X", &["Z"]),
        ticket("Y", &["X"]),
    ]);

    // A closing ticket's own readiness is an open ticket's; a dependent of
    // it is blocked for its own reason, and not for an open dependency.
    assert_eq!(readiness(&graph, "A"), (ReadinessState::Ready, vec![]));
    assert_eq!(
        readiness(&graph, "B"),
        (
            ReadinessState::Blocked,
            vec![("closing_dependency", names(&["A"]))]
        )
    );
    assert_eq!(
        readiness(&graph, "C"),
        (
            ReadinessState::Blocked,
            vec![("open_dependency", names(&["B"]))]
        )
    );
    assert_eq!(
        readiness(&graph, "X"),
        (
            ReadinessState::Blocked,
            vec![("unresolved_dependency", names(&["Z"]))]
        )
    );
    assert!(graph.is_closing("A") && graph.is_closing("X"));
    assert!(!graph.is_closing("B") && !graph.is_closing("Missing"));

    // A tree line calls it closing, and it is not closed.
    let tree = graph.tree("B", false, None).unwrap();
    assert_eq!(
        tree.entries
            .iter()
            .map(|entry| (entry.id, entry.state))
            .collect::<Vec<_>>(),
        [("A", DependencyState::Closing)]
    );
    assert_eq!(graph.made_ready("A"), Some((vec![], false)));

    // The plan computes with closing tickets as open nodes and then leaves
    // them out: a batch keeps its number, and one left empty is listed
    // empty here, for the caller to drop. A ticket that waits for an
    // unplannable closing ticket is unplannable, and the closing ticket is
    // not listed.
    let plan = graph.plan();
    assert_eq!(plan.batches, [vec![], vec!["B"], vec!["C"]]);
    assert_eq!(
        unplannable(&plan),
        [(
            "Y".to_owned(),
            vec![("unplannable_dependency", names(&["X"]))]
        )]
    );
}

#[test]
fn critical_path_gives_closing_tickets_no_length() {
    // The longest chain counts tickets, and a closing ticket is not one of
    // them: B waits for A, which counts for nothing, so C and D, two
    // tickets, are longer than B alone. Were A a ticket of the chain and
    // dropped afterwards, B, the lower ID, would end the chain.
    let beside = graph([
        closing("A", &[]),
        ticket("B", &["A"]),
        ticket("C", &[]),
        ticket("D", &["C"]),
    ]);
    assert_eq!(beside.critical_path(), ["C", "D"]);

    // A closing ticket in the middle of a chain adds nothing to it and is
    // left out of it.
    let through = graph([
        ticket("P", &[]),
        closing("A", &["P"]),
        ticket("R", &["A"]),
        ticket("Q", &[]),
    ]);
    assert_eq!(through.critical_path(), ["P", "R"]);

    // Only closing tickets: there is no chain.
    let only = graph([closing("A", &[]), closing("B", &["A"])]);
    assert!(only.critical_path().is_empty());
}

#[test]
fn tickets_on_or_behind_a_cycle_or_an_unresolved_dependency_are_unplannable() {
    let graph = graph([
        ticket("A", &["B"]),
        ticket("B", &["A"]),
        // Behind the cycle, then behind that.
        ticket("C", &["A", "P"]),
        ticket("D", &["C"]),
        // Behind an ID that is no ticket's, then behind that.
        ticket("E", &["Z", "P"]),
        ticket("F", &["E", "C"]),
        // Plannable, and one that waits only for a closed ticket that
        // itself waited for the cycle.
        ticket("P", &[]),
        closed("Q", &["A", "Z"]),
        ticket("R", &["Q", "P"]),
    ]);

    let plan = graph.plan();
    assert_eq!(plan.batches, [["P"], ["R"]]);
    let cycle = ("dependency_cycle", names(&["A", "B"]));
    assert_eq!(
        unplannable(&plan),
        [
            ("A".to_owned(), vec![cycle.clone()]),
            ("B".to_owned(), vec![cycle]),
            (
                "C".to_owned(),
                vec![("unplannable_dependency", names(&["A"]))]
            ),
            (
                "D".to_owned(),
                vec![("unplannable_dependency", names(&["C"]))]
            ),
            (
                "E".to_owned(),
                vec![("unresolved_dependency", names(&["Z"]))]
            ),
            (
                "F".to_owned(),
                vec![
                    ("unplannable_dependency", names(&["E"])),
                    ("unplannable_dependency", names(&["C"])),
                ]
            ),
        ]
    );
    // No chain runs through a ticket that cannot be planned.
    assert_eq!(graph.critical_path(), ["P", "R"]);
    // Every open ticket is in the plan exactly once.
    let mut planned: Vec<&str> = plan.batches.concat();
    planned.extend(plan.unplannable.iter().map(|(id, _)| *id));
    planned.sort_unstable();
    assert_eq!(planned, ["A", "B", "C", "D", "E", "F", "P", "R"]);
}

#[test]
fn the_critical_path_breaks_ties_toward_the_lower_id() {
    // Two chains of three end at E and F; each has two ways back.
    let graph = graph([
        ticket("A", &[]),
        ticket("B", &[]),
        ticket("C", &["B", "A"]),
        ticket("D", &["B", "A"]),
        ticket("F", &["D", "C"]),
        ticket("E", &["D", "C"]),
        // Shorter, with the lowest ID of all at its end.
        ticket("0", &["A"]),
    ]);

    assert_eq!(graph.critical_path(), ["A", "C", "E"]);
    assert_eq!(graph.plan().batches.len(), 3);
}

#[test]
fn a_node_given_twice_and_a_dependency_given_twice_each_count_once() {
    let graph = graph([
        ticket("A", &["B"]),
        ticket("A", &["C", "C", "Z", "Z"]),
        ticket("C", &[]),
    ]);

    assert_eq!(
        readiness(&graph, "A"),
        (
            ReadinessState::Blocked,
            vec![
                ("open_dependency", names(&["C"])),
                ("unresolved_dependency", names(&["Z"])),
            ]
        )
    );
    assert_eq!(lines(&graph, "C", true, None), ["A"]);
    assert_eq!(graph.plan().batches, [["C"]]);
}

/// Deep and wide enough that a walk that recursed, or that looked at each
/// ticket once for every other, would not finish.
const MANY: usize = 100_000;

fn numbered(number: usize) -> String {
    format!("T{number:07}")
}

#[test]
fn a_very_long_chain_is_walked_without_recursion() {
    // Ticket n depends on ticket n - 1.
    let chain = graph((0..MANY).map(|number| TicketNode {
        id: numbered(number),
        closed: false,
        closing: false,
        parent: number.checked_sub(1).map(numbered),
        deps: number.checked_sub(1).map(numbered).into_iter().collect(),
    }));
    let (first, last) = (numbered(0), numbered(MANY - 1));

    assert!(cycles(&chain).is_empty());
    let plan = chain.plan();
    assert_eq!(plan.batches.len(), MANY);
    assert_eq!(plan.batches[0], [first.as_str()]);
    let path = chain.critical_path();
    assert_eq!(path.len(), MANY);
    assert_eq!((path[0], path[MANY - 1]), (first.as_str(), last.as_str()));
    let down = chain.tree(&last, false, None).unwrap();
    assert_eq!(down.entries.len(), MANY - 1);
    assert_eq!(down.entries[MANY - 2].depth as usize, MANY - 1);
    assert_eq!(
        chain.tree(&first, true, None).unwrap().entries.len(),
        MANY - 1
    );
    assert_eq!(chain.tree(&last, false, Some(3)).unwrap().entries.len(), 3);

    // Closed into one ring, every ticket is on the one cycle.
    let ring = graph((0..MANY).map(|number| TicketNode {
        id: numbered(number),
        closed: false,
        closing: false,
        parent: Some(numbered((number + 1) % MANY)),
        deps: vec![numbered((number + 1) % MANY)],
    }));
    let found = cycles(&ring);
    assert_eq!(
        found
            .iter()
            .map(|(kind, ids)| (*kind, ids.len()))
            .collect::<Vec<_>>(),
        [("deps", MANY), ("parent", MANY)]
    );
    // Each of them names the cycle, by no more of its IDs than a reason
    // holds, so the result does not grow with the square of the cycle.
    let plan = ring.plan();
    assert_eq!(plan.unplannable.len(), MANY);
    let lowest: Vec<String> = (0..CYCLE_IDS_IN_A_REASON).map(numbered).collect();
    for (id, reasons) in [&plan.unplannable[0], &plan.unplannable[MANY - 1]] {
        assert_eq!(reasons.len(), 1);
        assert_eq!((&reasons[0].ids, reasons[0].complete), (&lowest, false));
        let readiness = ring.readiness(id).unwrap();
        assert_eq!(readiness.reasons.len(), 2);
        assert_eq!(
            (&readiness.reasons[1].ids, readiness.reasons[1].complete),
            (&lowest, false)
        );
    }
    assert!(ring.critical_path().is_empty());
    assert_eq!(ring.tree(&first, false, None).unwrap().entries.len(), MANY);
}

#[test]
fn a_very_wide_graph_is_walked_once() {
    // One ticket that every other waits for, and one that waits for all.
    let hub = numbered(0);
    let sink = numbered(MANY);
    let mut nodes: Vec<TicketNode> = (1..MANY)
        .map(|number| ticket(&numbered(number), &[&hub]))
        .collect();
    nodes.push(ticket(&hub, &[]));
    nodes.push(TicketNode {
        id: sink.clone(),
        closed: false,
        closing: false,
        parent: None,
        deps: (0..MANY).map(numbered).collect(),
    });
    let graph = graph(nodes);

    let plan = graph.plan();
    assert_eq!(
        plan.batches.iter().map(Vec::len).collect::<Vec<_>>(),
        [1, MANY - 1, 1]
    );
    assert_eq!(
        graph.critical_path(),
        [hub.as_str(), numbered(1).as_str(), sink.as_str()]
    );
    // The hub is one step from the sink, so it is expanded there and is a
    // repeated line under every other ticket.
    let down = graph.tree(&sink, false, None).unwrap();
    assert_eq!(down.entries.len(), 2 * MANY - 1);
    assert_eq!(
        down.entries.iter().filter(|entry| entry.repeated).count(),
        MANY - 1
    );
    assert_eq!(
        graph.tree(&hub, true, None).unwrap().entries.len(),
        2 * MANY - 1
    );
    assert_eq!(graph.readiness(&sink).unwrap().reasons.len(), MANY);
}

#[test]
fn a_reason_names_a_whole_cycle_until_it_is_longer_than_a_reason_holds() {
    let ring = |length: usize| {
        graph((0..length).map(|number| TicketNode {
            id: numbered(number),
            closed: false,
            closing: false,
            parent: None,
            deps: vec![numbered((number + 1) % length)],
        }))
    };
    for (length, complete) in [
        (CYCLE_IDS_IN_A_REASON, true),
        (CYCLE_IDS_IN_A_REASON + 1, false),
    ] {
        let ring = ring(length);
        let named: Vec<String> = (0..CYCLE_IDS_IN_A_REASON).map(numbered).collect();
        let last = numbered(length - 1);
        let reason = ring.readiness(&last).unwrap().reasons.pop().unwrap();
        assert_eq!(reason.code, ReadinessReasonCode::DependencyCycle);
        assert_eq!(
            (&reason.ids, reason.complete),
            (&named, complete),
            "{length}"
        );
        let plan = ring.plan();
        let reason = &plan.unplannable[length - 1].1[0];
        assert_eq!(
            (&reason.ids, reason.complete),
            (&named, complete),
            "{length}"
        );
        // The cycles read always lists it whole.
        assert_eq!(ring.cycles()[0].ids.len(), length);
    }
    // Every other reason is about one ticket and is always complete.
    let waiting = graph([ticket("A", &["B", "Z"]), ticket("B", &[])]);
    assert!(
        waiting
            .readiness("A")
            .unwrap()
            .reasons
            .iter()
            .all(|reason| reason.complete)
    );
}

#[test]
fn a_ticket_names_the_whole_cycle_it_is_on_in_either_field() {
    let graph = graph([
        // A ring of three, one of them closed, and a ticket that only
        // leads into it.
        ticket("a", &["c"]),
        closed("b", &["a"]),
        ticket("c", &["b"]),
        ticket("d", &["a"]),
        // A ticket that depends on itself, and one that is its own parent.
        ticket("e", &["e"]),
        child("f", "f"),
        // A parent ring of two, and a child of it.
        child("g", "h"),
        child("h", "g"),
        child("i", "g"),
    ]);

    for id in ["a", "b", "c"] {
        assert_eq!(
            graph.dependency_cycle_ids(id),
            Some(names(&["a", "b", "c"]))
        );
        assert_eq!(graph.parent_cycle_ids(id), None);
    }
    assert_eq!(graph.dependency_cycle_ids("d"), None);
    assert_eq!(graph.dependency_cycle_ids("e"), Some(names(&["e"])));
    assert_eq!(graph.parent_cycle_ids("f"), Some(names(&["f"])));
    assert_eq!(graph.parent_cycle_ids("g"), Some(names(&["g", "h"])));
    assert_eq!(graph.parent_cycle_ids("h"), Some(names(&["g", "h"])));
    assert_eq!(graph.parent_cycle_ids("i"), None);
    assert_eq!(graph.dependency_cycle_ids("g"), None);
    // An ID that is no ticket's is on no cycle.
    assert_eq!(graph.dependency_cycle_ids("z"), None);
    assert_eq!(graph.parent_cycle_ids("z"), None);
}

#[test]
fn made_ready_is_the_direct_dependents_with_every_dependency_closed() {
    let graph = graph([
        closed("t", &[]),
        closed("done", &[]),
        ticket("z", &["t"]),
        ticket("a", &["t", "done"]),
        // Waiting for another open ticket.
        ticket("open", &[]),
        ticket("m", &["t", "open"]),
        // Review Focus 3: an ID no ticket holds.
        ticket("u", &["t", "absent"]),
        // Named twice, and listed once.
        ticket("twice", &["t", "t"]),
        // Closed itself.
        closed("c", &["t"]),
        // Not a direct dependent, and not ready either.
        ticket("indirect", &["z"]),
        // Ready, and nothing to do with `t`.
        ticket("elsewhere", &["done"]),
    ]);
    assert_eq!(graph.made_ready("t"), Some((vec!["a", "twice", "z"], true)));
}

#[test]
fn made_ready_is_empty_and_says_so_for_a_ticket_that_reads_open() {
    let graph = graph([ticket("t", &[]), ticket("d", &["t"])]);
    assert_eq!(graph.made_ready("t"), Some((vec![], false)));
}

#[test]
fn made_ready_never_lists_the_ticket_itself() {
    assert_eq!(
        graph([closed("t", &["t"])]).made_ready("t"),
        Some((vec![], true))
    );
    assert_eq!(
        graph([ticket("t", &["t"])]).made_ready("t"),
        Some((vec![], false))
    );
}

#[test]
fn made_ready_has_no_answer_for_an_id_that_is_no_tickets() {
    assert_eq!(graph([ticket("t", &[])]).made_ready("absent"), None);
}

#[test]
fn made_ready_is_empty_with_no_dependents() {
    assert_eq!(
        graph([closed("t", &[])]).made_ready("t"),
        Some((vec![], true))
    );
}

/// A comment on B, which only a commit made outside Manyhands adds.
const COMMENT_ON_OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD9";

/// B's ticket depending on A.
fn other_on_ticket() -> String {
    ticket_source(OTHER, "Other", &format!("deps:\n- {TICKET}\n"))
}

/// Commits `text` at `path` in B's worktree with Git alone.
fn commit_in_other(f: &Fixture, path: &str, text: &str) {
    write(&f.worktree(OTHER), path, text);
    commit(&Repository::open(f.worktree(OTHER)).unwrap(), &[path]);
}

/// B's context as listing finds it.
fn other_context(f: &Fixture) -> ListedContext {
    listed_context(&f.root, &ContextKey::Item(item(OTHER))).unwrap()
}

/// The basis the index stores for B's context, and when it was indexed.
fn stored_basis_of_other(f: &Fixture) -> (Basis, i64) {
    let (basis, indexed_at): (String, i64) = f
        .index()
        .query_row(
            "SELECT basis, indexed_at FROM contexts WHERE item_id = ?1",
            [OTHER],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    (Basis::decode(&basis).unwrap(), indexed_at)
}

/// Whether B's context holds a file written too close to when it was
/// indexed for its stat to be trusted.
fn other_is_racy(f: &Fixture) -> bool {
    let (stored, indexed_at) = stored_basis_of_other(f);
    let git = Repository::open(&f.root).unwrap();
    let now = stat_basis(&git, &f.root, &other_context(f), Some(&stored), indexed_at);
    matches!(check(&stored, &now, indexed_at), BasisCheck::Racy(_))
}

/// B comes to depend on A by an edit its stat does not show, as within one
/// tick of a filesystem with coarse timestamps: the stored basis is given
/// the stat of B's files as they are after the edit, and keeps the hashes of
/// what they held before.
fn edit_other_under_its_stored_stat(f: &Fixture) {
    write(&f.worktree(OTHER), &ticket_path(OTHER), &other_on_ticket());
    let (stored, _) = stored_basis_of_other(f);
    let git = Repository::open(&f.root).unwrap();
    let mut now = stat_basis(&git, &f.root, &other_context(f), None, 0);
    for file in &mut now.files {
        file.hash = stored
            .files
            .iter()
            .find(|before| before.path == file.path)
            .and_then(|before| before.hash);
    }
    f.index()
        .execute(
            "UPDATE contexts SET basis = ?1 WHERE item_id = ?2",
            rusqlite::params![now.encode(), OTHER],
        )
        .unwrap();
}

/// A save that sets a ticket's relationships checks them against every
/// context, and reads from disk each one whose basis no longer holds since
/// the index stored it, writing nothing to the index; `ticket check` reads
/// the index alone. A is the fixture's `TICKET` and B its `OTHER`, each in a
/// worktree of its own, and C its `SPARE`, on the primary only. In each case
/// one context changes outside Manyhands, B's or the primary's, so the index
/// still holds it as it was.
///
/// Every context was written moments before it was indexed, so its stat
/// alone cannot vouch for it: a context nothing changed is not read, as its
/// files still hold what the index hashed, and one whose file changed under
/// the same stat is.
#[test]
fn a_relationship_check_reads_a_moved_context_from_disk() {
    /// (case, how a context changes, the context that moved and is read,
    /// what a save of A sets as its one dependency, and the code and IDs it
    /// is refused with)
    type Case = (
        &'static str,
        fn(&Fixture),
        &'static str,
        &'static str,
        ResultCode,
        &'static [&'static str],
    );
    let cases: [Case; 4] = [
        (
            "B comes to depend on A by a commit",
            |f| commit_in_other(f, &ticket_path(OTHER), &other_on_ticket()),
            "OTHER",
            OTHER,
            ResultCode::RelationshipCycle,
            &[TICKET, OTHER],
        ),
        (
            "C comes to depend on A by a commit on the primary",
            |f| {
                let path = ticket_path(SPARE);
                write(
                    &f.root,
                    &path,
                    &ticket_source(SPARE, "Spare", &format!("deps:\n- {TICKET}\n")),
                );
                commit(&Repository::open(&f.root).unwrap(), &[&path]);
            },
            "primary",
            SPARE,
            ResultCode::RelationshipCycle,
            &[TICKET, SPARE],
        ),
        (
            "a comment on B is committed",
            |f| {
                commit_in_other(
                    f,
                    &format!(".manyhands/comments/{OTHER}/{COMMENT_ON_OTHER}.md"),
                    &format!(
                        "---\nmanyhands_managed: true\nmanyhands_kind: comment\n\
                         id: {COMMENT_ON_OTHER}\nitem_id: {OTHER}\n\
                         created_at: 2026-11-01T00:00:00Z\n---\nA comment.\n"
                    ),
                );
            },
            "OTHER",
            COMMENT_ON_OTHER,
            ResultCode::InvalidRelationship,
            &[COMMENT_ON_OTHER],
        ),
        (
            "B comes to depend on A by an edit its stat does not show",
            edit_other_under_its_stored_stat,
            "OTHER",
            OTHER,
            ResultCode::RelationshipCycle,
            &[TICKET, OTHER],
        ),
    ];
    for (case, change, moved, target, code, rejected) in cases {
        let f = Fixture::new();
        let repo = f.service.resolve_repository(&f.root).unwrap();
        let proposed = ProposedRelationships {
            deps: vec![item(target)],
            parent: None,
        };

        // With nothing changed since it was stored, no context is read,
        // though B, written just before it was indexed, is racy.
        assert!(other_is_racy(&f), "{case}");
        let unmoved = f.watch(|| {
            let check = f
                .service
                .check_ticket_relationships_reading_moved_contexts(&repo, &item(TICKET), &proposed)
                .unwrap();
            assert_eq!(check.rejection, None, "{case}");
        });
        assert!(unmoved.observed.is_empty(), "{case}: {:?}", unmoved.counts);

        change(&f);
        let index_only = f
            .service
            .check_ticket_relationships(&repo, &item(TICKET), &proposed)
            .unwrap();
        assert_eq!(index_only.rejection, None, "{case}");

        let observation = f
            .service
            .show_item(&repo, &item(TICKET))
            .unwrap()
            .observation
            .unwrap();
        let saved = f.watch(|| {
            let envelope = f.execute(Mutation::TicketSave(TicketSaveInput {
                root: f.root.clone(),
                id: item(TICKET),
                draft: TicketDraft {
                    title: "Ticket".to_owned(),
                    ticket_type: "task".to_owned(),
                    status: "open".to_owned(),
                    project: None,
                    team: None,
                    body: "Body of Ticket.\n".to_owned(),
                },
                deps: RelationshipWrite::Set(vec![target.to_owned()]),
                parent: RelationshipWrite::Unchanged,
                observation,
                metadata: Default::default(),
                fields: Default::default(),
            }));
            assert_eq!(envelope.code, code, "{case}: {envelope:?}");
            let Some(MutationDataDto::Ticket(data)) = &envelope.data else {
                panic!("{case}: no ticket data: {envelope:?}");
            };
            assert_eq!(data.rejected, rejected, "{case}");
        });
        // That context alone moved, and was read; the index is as it was.
        assert_eq!(saved.observed, BTreeSet::from([moved]), "{case}");
        assert_eq!(saved.after, saved.before, "{case}");
    }
}

/// The save's check observes a moved context before its read session, and
/// a store of that context can land between the two. A store with a later
/// indexed time than the observation's start came from an observation begun
/// after it: the read keeps its stored rows and does not use the one it
/// made. A store from before the observation began is what it replaces.
///
/// B comes to depend on A in its worktree, outside Manyhands, and is
/// observed. Its stored rows still hold it as depending on nothing, so
/// whether B reads as blocked by A says which copy the read took; its
/// indexed time is set by hand on either side of the observation's start.
#[test]
fn a_store_landing_after_the_check_observed_a_context_keeps_its_rows() {
    let f = Fixture::new();
    let repo = f.service.resolve_repository(&f.root).unwrap();
    commit_in_other(&f, &ticket_path(OTHER), &other_on_ticket());
    let moved = MovedContexts::observe(&f.service, &repo).unwrap();
    let started_at = moved
        .0
        .iter()
        .find(|(key, _)| *key == ContextKey::Item(item(OTHER)))
        .map(|(_, observation)| observation.started_at_ns)
        .expect("B moved");

    // (case, B's stored indexed time, what B reads as)
    let cases = [
        (
            "stored before it was observed",
            started_at - 1,
            ReadinessState::Blocked,
        ),
        (
            "stored as it was observed",
            started_at,
            ReadinessState::Blocked,
        ),
        (
            "stored after it was observed",
            started_at + 1,
            ReadinessState::Ready,
        ),
    ];
    for (case, indexed_at, readiness) in cases {
        f.index()
            .execute(
                "UPDATE contexts SET indexed_at = ?1 WHERE item_id = ?2",
                rusqlite::params![indexed_at, OTHER],
            )
            .unwrap();
        let read = f
            .service
            .read_tickets_naming(&repo, &[], Some(&moved), |tickets| {
                Ok(tickets.graph().readiness_state(OTHER))
            })
            .unwrap();
        assert_eq!(read, Some(readiness), "{case}");
    }
}
