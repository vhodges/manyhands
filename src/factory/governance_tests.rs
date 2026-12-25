use std::collections::BTreeMap;
use std::path::PathBuf;

use super::GovernanceState::{self, Conflict as C, Governed as G, None as N, Unreadable as U};
use super::{
    ApprovedCoverage, DefinitionDigest, DefinitionFile, DefinitionProblem, DefinitionProblemCode,
    DefinitionSet, RegisteredSet, RepositoryUrl, WORKFLOW_PATH, Workflow, governance,
};
use crate::results::ResultCode;

type Set = Result<Option<DefinitionSet>, ResultCode>;

fn url(text: &str) -> RepositoryUrl {
    RepositoryUrl::parse(text).unwrap()
}

/// A registration at `root` with `url` (as written) and `set`.
fn reg(root: &str, url_text: Option<&str>, set: Set) -> RegisteredSet {
    RegisteredSet {
        root: PathBuf::from(root),
        url: url_text.map(url),
        pull_request: false,
        tip_exists: set.is_ok(),
        has_configuration: true,
        set,
    }
}

fn in_pull_request_mode(mut registered: RegisteredSet) -> RegisteredSet {
    registered.pull_request = true;
    registered
}

/// A registration with a pending enable setup: no configuration, no URL,
/// no set.
fn pending_enable(root: &str) -> RegisteredSet {
    RegisteredSet {
        has_configuration: false,
        tip_exists: false,
        ..reg(root, None, Ok(None))
    }
}

fn workflow_file(text: &str) -> DefinitionFile {
    DefinitionFile {
        path: WORKFLOW_PATH.into(),
        bytes: Some(text.as_bytes().to_vec()),
        digest: Some(DefinitionDigest::of(text.as_bytes())),
    }
}

fn serves_text(serves: &[&str], tag: &str) -> String {
    let list: Vec<String> = serves.iter().map(|text| format!("{text:?}")).collect();
    format!("serves = [{}]\n# {tag}\n", list.join(", "))
}

fn problem(code: DefinitionProblemCode, key: Option<&str>) -> DefinitionProblem {
    DefinitionProblem {
        path: WORKFLOW_PATH.into(),
        code,
        key: key.map(String::from),
    }
}

/// A valid set whose workflow `serves` the URLs as written; `tag` makes its
/// file differ from another's.
fn hub(serves: &[&str], tag: &str) -> DefinitionSet {
    DefinitionSet {
        workflow: Some(Ok(Workflow {
            statuses: vec!["open".into()],
            approval: "open".into(),
            reserved_statuses: vec![],
            reserved_fields: vec![],
            serves: serves.iter().map(|text| (*text).to_owned()).collect(),
            queues: vec![],
            actions: BTreeMap::new(),
        })),
        files: vec![workflow_file(&serves_text(serves, tag))],
        agents: vec![],
        problems: vec![],
    }
}

fn own(tag: &str) -> Set {
    Ok(Some(hub(&[], tag)))
}

fn serving(serves: &[&str], tag: &str) -> Set {
    Ok(Some(hub(serves, tag)))
}

/// A workflow that is TOML but invalid (a queue without a name): it has
/// `serves` in its bytes and no parsed workflow.
fn invalid_but_parses(serves: &[&str], tag: &str) -> Set {
    Ok(Some(DefinitionSet {
        workflow: Some(Err(vec![problem(
            DefinitionProblemCode::MissingKey,
            Some("queue[0].name"),
        )])),
        files: vec![workflow_file(&serves_text(serves, tag))],
        agents: vec![],
        problems: vec![],
    }))
}

/// A set whose workflow parsed and which is invalid for a set-level reason.
fn invalid_set(serves: &[&str], tag: &str) -> Set {
    let mut set = hub(serves, tag);
    set.problems.push(DefinitionProblem {
        path: ".manyhands/factory/agents".into(),
        code: DefinitionProblemCode::WorkflowMissing,
        key: None,
    });
    assert!(!set.is_valid());
    Ok(Some(set))
}

fn malformed(tag: &str) -> Set {
    // The text is not TOML, so no `serves` can be read from it.
    let text = format!("serves = [\"hub:b\"\n# {tag}\n");
    Ok(Some(DefinitionSet {
        workflow: Some(Err(vec![problem(
            DefinitionProblemCode::MalformedToml,
            None,
        )])),
        files: vec![workflow_file(&text)],
        agents: vec![],
        problems: vec![],
    }))
}

/// A set with agent files and no workflow.
fn without_workflow() -> Set {
    let agent = b"---\nharness: claude\n---\nWork.\n";
    Ok(Some(DefinitionSet {
        workflow: None,
        files: vec![DefinitionFile {
            path: ".manyhands/factory/agents/a.md".into(),
            bytes: Some(agent.to_vec()),
            digest: Some(DefinitionDigest::of(agent)),
        }],
        agents: vec![],
        problems: vec![DefinitionProblem {
            path: ".manyhands/factory/agents".into(),
            code: DefinitionProblemCode::WorkflowMissing,
            key: None,
        }],
    }))
}

/// A factory directory with no definition file: only a path that is not one.
fn readme_only() -> Set {
    Ok(Some(DefinitionSet {
        workflow: None,
        files: vec![],
        agents: vec![],
        problems: vec![DefinitionProblem {
            path: ".manyhands/factory/README.md".into(),
            code: DefinitionProblemCode::UnexpectedPath,
            key: None,
        }],
    }))
}

fn approvals(rows: &[(&str, &[&str])]) -> ApprovedCoverage {
    let mut approved = ApprovedCoverage::new();
    for (source, serves) in rows {
        approved.insert(url(source), serves.iter().map(|text| url(text)).collect());
    }
    approved
}

const HUB: &str = "ssh://git@Hub:22/org/hub.git/";
const B: &str = "git@host:org/b.git";
const CC: &str = "host:org/c";
const OTHER: &str = "ssh://host/org/other";
const MISSING: &str = "ssh://host/org/nobody";

/// A row: label, registrations, approvals, the governance each root is
/// expected to have (state and the roots of its sources), whether every
/// registration is complete, and the keys of the `unmatched_url` problems.
struct Row {
    label: &'static str,
    sets: Vec<RegisteredSet>,
    approved: Option<ApprovedCoverage>,
    expected: Vec<(&'static str, GovernanceState, Vec<&'static str>)>,
    complete: bool,
    /// The unmatched-url problems: the key and the root naming the source.
    unmatched: Vec<(&'static str, &'static str)>,
}

fn row(
    label: &'static str,
    sets: Vec<RegisteredSet>,
    expected: Vec<(&'static str, GovernanceState, Vec<&'static str>)>,
) -> Row {
    Row {
        label,
        sets,
        approved: None,
        expected,
        complete: true,
        unmatched: vec![],
    }
}

impl Row {
    fn approved(mut self, approved: ApprovedCoverage) -> Self {
        self.approved = Some(approved);
        self
    }

    fn incomplete(mut self) -> Self {
        self.complete = false;
        self
    }

    fn unmatched(mut self, problems: &[(&'static str, &'static str)]) -> Self {
        self.unmatched = problems.to_vec();
        self
    }
}

fn rows() -> Vec<Row> {
    let hub_approved = || approvals(&[(HUB, &[B])]);
    let hub_url = Some(HUB);
    let b_url = Some(B);
    vec![
        row(
            "no set gives none",
            vec![reg("/b", b_url, Ok(None))],
            vec![("/b", N, vec![])],
        ),
        row(
            "an own set governs by itself",
            vec![reg("/b", b_url, own("x"))],
            vec![("/b", G, vec!["/b"])],
        ),
        row(
            "a registration without a url is governed by its own set",
            vec![reg("/n", None, own("x"))],
            vec![("/n", G, vec!["/n"])],
        ),
        row(
            "a hub serving B governs B",
            vec![
                reg("/hub", hub_url, serving(&[B], "x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        ),
        row(
            "a hub and B's own set conflict at B",
            vec![
                reg("/hub", hub_url, serving(&[B], "x")),
                reg("/b", b_url, own("y")),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", C, vec!["/b", "/hub"])],
        ),
        row(
            "two hubs conflict at B",
            vec![
                reg("/hub1", hub_url, serving(&[B], "x")),
                reg("/hub2", Some(OTHER), serving(&[B], "y")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub1", G, vec!["/hub1"]),
                ("/hub2", G, vec!["/hub2"]),
                ("/b", C, vec!["/hub1", "/hub2"]),
            ],
        ),
        row(
            "an invalid hub whose workflow parses still covers",
            vec![
                reg("/hub", hub_url, invalid_but_parses(&[B], "x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        ),
        row(
            "an invalid set with a parsed workflow still covers",
            vec![
                reg("/hub", hub_url, invalid_set(&[B], "x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        ),
        row(
            "a hub whose workflow is malformed covers only itself",
            vec![
                reg("/hub", hub_url, malformed("x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", N, vec![])],
        ),
        row(
            "a hub with no workflow covers only itself",
            vec![
                reg("/hub", hub_url, without_workflow()),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", N, vec![])],
        ),
        row(
            "a hub in pull-request mode covers only itself",
            vec![
                in_pull_request_mode(reg("/hub", hub_url, serving(&[B], "x"))),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", N, vec![])],
        ),
        row(
            "a serves url that matches nothing is a problem at its index",
            vec![
                reg("/hub", hub_url, serving(&[B, MISSING], "x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        )
        .unmatched(&[("/hub", "serves[1]")]),
        row(
            "an unmatched url is found in an invalid workflow that parses",
            vec![
                reg("/hub", hub_url, invalid_but_parses(&[MISSING, B], "x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        )
        .unmatched(&[("/hub", "serves[0]")]),
        row(
            "two registrations of a served repository are both covered by the hub",
            vec![
                reg("/hub", hub_url, serving(&[B], "x")),
                reg("/b1", b_url, Ok(None)),
                reg("/b2", b_url, Ok(None)),
            ],
            vec![
                ("/hub", G, vec!["/hub"]),
                ("/b1", G, vec!["/hub"]),
                ("/b2", G, vec!["/hub"]),
            ],
        ),
        row(
            "two registrations of a served repository with one own set are one repository",
            vec![
                reg("/hub", hub_url, serving(&[B], "x")),
                reg("/b1", b_url, own("y")),
                reg("/b2", b_url, own("y")),
            ],
            vec![
                ("/hub", G, vec!["/hub"]),
                ("/b1", C, vec!["/b1", "/hub"]),
                ("/b2", C, vec!["/b1", "/hub"]),
            ],
        ),
        row(
            "two registrations of a hub with the same files are one source",
            vec![
                reg("/hub2", hub_url, serving(&[B], "x")),
                reg("/hub1", hub_url, serving(&[B], "x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub2", G, vec!["/hub1"]),
                ("/hub1", G, vec!["/hub1"]),
                ("/b", G, vec!["/hub1"]),
            ],
        ),
        row(
            "two registrations of a hub with different files conflict at B and at the hub",
            vec![
                reg("/hub1", hub_url, serving(&[B], "x")),
                reg("/hub2", hub_url, serving(&[B], "y")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub1", C, vec!["/hub1", "/hub2"]),
                ("/hub2", C, vec!["/hub1", "/hub2"]),
                ("/b", C, vec!["/hub1", "/hub2"]),
            ],
        ),
        row(
            "a hub that cannot be read covers nothing and leaves the rest incomplete",
            vec![
                reg("/hub", hub_url, Err(ResultCode::InvalidConfiguration)),
                reg("/b", b_url, Ok(None)),
                reg("/c", Some(CC), own("z")),
            ],
            vec![
                ("/hub", U, vec![]),
                ("/b", N, vec![]),
                ("/c", G, vec!["/c"]),
            ],
        )
        .incomplete(),
        row(
            "two registrations of one url, one with an own set, are governed alike",
            vec![
                reg("/u2", b_url, Ok(None)),
                reg("/u1", b_url, own("x")),
            ],
            vec![("/u2", G, vec!["/u1"]), ("/u1", G, vec!["/u1"])],
        ),
        row(
            "registrations without a url never merge",
            vec![reg("/n1", None, own("x")), reg("/n2", None, own("x"))],
            vec![("/n1", G, vec!["/n1"]), ("/n2", G, vec!["/n2"])],
        ),
        row(
            "a merged hub source with one registration in pull-request mode serves none",
            vec![
                reg("/hub1", hub_url, serving(&[B], "x")),
                in_pull_request_mode(reg("/hub2", hub_url, serving(&[B], "x"))),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub1", G, vec!["/hub1"]),
                ("/hub2", G, vec!["/hub1"]),
                ("/b", N, vec![]),
            ],
        ),
        row(
            "approved: a deleted workflow keeps covering",
            vec![
                reg("/hub", hub_url, without_workflow()),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        )
        .approved(hub_approved()),
        row(
            "approved: a workflow that does not parse keeps covering",
            vec![
                reg("/hub", hub_url, malformed("x")),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        )
        .approved(hub_approved()),
        row(
            "approved: a workflow that no longer lists B keeps covering B, and a new C is covered at once",
            vec![
                reg("/hub", hub_url, serving(&[CC], "x")),
                reg("/b", b_url, Ok(None)),
                reg("/c", Some(CC), Ok(None)),
            ],
            vec![
                ("/hub", G, vec!["/hub"]),
                ("/b", G, vec!["/hub"]),
                ("/c", G, vec!["/hub"]),
            ],
        )
        .approved(hub_approved()),
        row(
            "approved: a deleted factory directory keeps covering",
            vec![reg("/hub", hub_url, Ok(None)), reg("/b", b_url, Ok(None))],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        )
        .approved(hub_approved()),
        row(
            "approved: a hub that turned to pull-request mode keeps covering by its approved serves only",
            vec![
                in_pull_request_mode(reg("/hub", hub_url, serving(&[CC], "x"))),
                reg("/b", b_url, Ok(None)),
                reg("/c", Some(CC), Ok(None)),
            ],
            vec![
                ("/hub", G, vec!["/hub"]),
                ("/b", G, vec!["/hub"]),
                ("/c", N, vec![]),
            ],
        )
        .approved(hub_approved()),
        row(
            "approved: a hub with no approvals in pull-request mode covers only itself",
            vec![
                in_pull_request_mode(reg("/hub", hub_url, serving(&[B], "x"))),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", N, vec![])],
        )
        .approved(approvals(&[(OTHER, &[B])])),
        row(
            "approved: a url with agent approvals only (no approved workflow) and no set is no source",
            vec![reg("/hub", hub_url, Ok(None)), reg("/b", b_url, Ok(None))],
            vec![("/hub", N, vec![]), ("/b", N, vec![])],
        )
        .approved(approvals(&[(OTHER, &[B])])),
        row(
            "approved: a hub whose tip adds C covers C at once and keeps B",
            vec![
                reg("/hub", hub_url, serving(&[B, CC], "x")),
                reg("/b", b_url, Ok(None)),
                reg("/c", Some(CC), Ok(None)),
            ],
            vec![
                ("/hub", G, vec!["/hub"]),
                ("/b", G, vec!["/hub"]),
                ("/c", G, vec!["/hub"]),
            ],
        )
        .approved(hub_approved()),
        row(
            "a factory directory with no definition file is no set, so a hub governs it",
            vec![
                reg("/hub", hub_url, serving(&[B], "x")),
                reg("/b", b_url, readme_only()),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        ),
        row(
            "a factory directory with no definition file governs nothing without a hub",
            vec![reg("/b", b_url, readme_only())],
            vec![("/b", N, vec![])],
        ),
        row(
            "approved: a hub whose factory directory holds no definition file keeps covering",
            vec![
                reg("/hub", hub_url, readme_only()),
                reg("/b", b_url, Ok(None)),
            ],
            vec![("/hub", G, vec!["/hub"]), ("/b", G, vec!["/hub"])],
        )
        .approved(hub_approved()),
        row(
            "approved: a fetched and a never-fetched clone of a hub are one source",
            vec![
                reg("/hub2", hub_url, serving(&[B], "x")),
                reg("/hub1", hub_url, Ok(None)),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub2", G, vec!["/hub1"]),
                ("/hub1", G, vec!["/hub1"]),
                ("/b", G, vec!["/hub1"]),
            ],
        )
        .approved(hub_approved()),
        row(
            "approved: two clones of a hub with no set are one source",
            vec![
                reg("/hub2", hub_url, Ok(None)),
                reg("/hub1", hub_url, Ok(None)),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub2", G, vec!["/hub1"]),
                ("/hub1", G, vec!["/hub1"]),
                ("/b", G, vec!["/hub1"]),
            ],
        )
        .approved(hub_approved()),
        row(
            "approved: a registration without a url is unreadable and the rest incomplete",
            vec![reg("/n", None, own("x")), reg("/b", b_url, own("y"))],
            vec![("/n", U, vec![]), ("/b", G, vec!["/b"])],
        )
        .approved(hub_approved())
        .incomplete(),
        row(
            "approved: a pending enable setup is neither unreadable nor in the way",
            vec![
                reg("/hub", hub_url, serving(&[B], "x")),
                pending_enable("/p"),
                reg("/b", b_url, Ok(None)),
            ],
            vec![
                ("/hub", G, vec!["/hub"]),
                ("/p", N, vec![]),
                ("/b", G, vec!["/hub"]),
            ],
        )
        .approved(hub_approved()),
    ]
}

/// Why a registration is unreadable: its own failure, or, where approvals
/// are read, having no URL.
fn unreadable_code(registered: &RegisteredSet, approvals_read: bool) -> Option<ResultCode> {
    match &registered.set {
        Err(code) => Some(*code),
        Ok(_) if approvals_read && registered.has_configuration && registered.url.is_none() => {
            Some(ResultCode::PublicationRemoteRequired)
        }
        Ok(_) => None,
    }
}

#[test]
fn every_coverage_row_governs_as_designed() {
    let mut wrong = Vec::new();
    for row in rows() {
        let result = governance(&row.sets, row.approved.as_ref());
        let actual: Vec<_> = result
            .repositories
            .iter()
            .map(|governed| {
                (
                    governed.root.to_str().unwrap().to_owned(),
                    governed.state,
                    governed
                        .sources
                        .iter()
                        .map(|source| source.to_str().unwrap().to_owned())
                        .collect::<Vec<_>>(),
                    governed.code,
                    governed.complete,
                )
            })
            .collect();
        let expected: Vec<_> = row
            .expected
            .iter()
            .zip(&row.sets)
            .map(|((root, state, sources), registered)| {
                (
                    (*root).to_owned(),
                    *state,
                    sources.iter().map(|source| (*source).to_owned()).collect(),
                    unreadable_code(registered, row.approved.is_some()),
                    row.complete,
                )
            })
            .collect();
        if actual != expected {
            wrong.push(format!("{}: {actual:?}, expected {expected:?}", row.label));
        }
        let unreadable: Vec<_> = row
            .sets
            .iter()
            .filter(|registered| unreadable_code(registered, row.approved.is_some()).is_some())
            .map(|registered| registered.root.clone())
            .collect();
        if result.unreadable != unreadable {
            wrong.push(format!(
                "{}: unreadable {:?}, expected {unreadable:?}",
                row.label, result.unreadable
            ));
        }
        let problems: Vec<_> = row
            .unmatched
            .iter()
            .map(|(root, key)| {
                (
                    PathBuf::from(root),
                    problem(DefinitionProblemCode::UnmatchedUrl, Some(key)),
                )
            })
            .collect();
        if result.problems != problems {
            wrong.push(format!(
                "{}: problems {:?}, expected {problems:?}",
                row.label, result.problems
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Each source is listed by name with every member, so a read can tell which
/// source a registration belongs to when the source is named by another root.
#[test]
fn governance_lists_each_source_with_its_members() {
    let paths = |roots: &[&str]| roots.iter().map(PathBuf::from).collect::<Vec<_>>();
    // Two clones of one URL with the same files are one source named by the
    // first root in byte order though `/b` came first; a third with other
    // files and a registration with no URL are sources of their own; a
    // registration with no set is none.
    let sets = [
        reg("/b", Some("hub:o/hub"), serving(&["hub:o/a"], "same")),
        reg("/a", Some("hub:o/hub"), serving(&["hub:o/a"], "same")),
        reg("/c", Some("hub:o/hub"), serving(&["hub:o/a"], "other")),
        reg("/d", None, own("d")),
        reg("/e", Some("hub:o/e"), Ok(None)),
    ];
    let result = governance(&sets, None);
    let listed: Vec<_> = result
        .sources
        .iter()
        .map(|source| (source.name.clone(), source.members.clone()))
        .collect();
    assert_eq!(
        listed,
        [
            (PathBuf::from("/a"), paths(&["/b", "/a"])),
            (PathBuf::from("/c"), paths(&["/c"])),
            (PathBuf::from("/d"), paths(&["/d"])),
        ]
    );
}
