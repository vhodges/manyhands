use std::collections::BTreeMap;

use git2::{Oid, Repository, Signature, Time};
use tempfile::TempDir;

use super::{DefinitionDigest, DefinitionProblem, DefinitionSet, read_definition_set};

pub(super) const REGULAR: i32 = 0o100644;
const EXECUTABLE: i32 = 0o100755;
const SYMLINK: i32 = 0o120000;
const WORKFLOW: &str = ".manyhands/factory/workflow.toml";
const GOOD: &[u8] = b"statuses = [\"open\"]\napproval = \"open\"\n";
const LIMIT: usize = 256 * 1024;
/// A valid agent file.
const AGENT: &[u8] = b"---\nharness: claude\ntake:\n  - queue: [q]\n---\nWork.\n";

type Entry<'a> = (&'a str, i32, Vec<u8>);
type Node<'a> = (Vec<&'a str>, i32, &'a [u8]);
/// A row: label, entries, problems as (path, code), files as (path, was read).
type Row<'a> = (
    &'a str,
    Vec<Entry<'a>>,
    Vec<(&'a str, &'a str)>,
    Vec<(&'a str, bool)>,
);

fn tree(repository: &Repository, entries: &[Node<'_>]) -> Oid {
    let mut builder = repository.treebuilder(None).unwrap();
    let mut directories: BTreeMap<&str, Vec<Node<'_>>> = BTreeMap::new();
    for (parts, mode, bytes) in entries {
        if let [name] = parts.as_slice() {
            let blob = repository.blob(bytes).unwrap();
            builder.insert(name, blob, *mode).unwrap();
        } else {
            directories
                .entry(parts[0])
                .or_default()
                .push((parts[1..].to_vec(), *mode, bytes));
        }
    }
    for (name, children) in directories {
        let oid = tree(repository, &children);
        builder.insert(name, oid, 0o040000).unwrap();
    }
    builder.write().unwrap()
}

/// A repository with one commit holding `entries`, and that commit.
pub(super) fn commit(entries: &[Entry<'_>]) -> (TempDir, Repository, Oid) {
    let directory = TempDir::new().unwrap();
    let repository = Repository::init(directory.path()).unwrap();
    let parts: Vec<_> = entries
        .iter()
        .map(|(path, mode, bytes)| (path.split('/').collect(), *mode, bytes.as_slice()))
        .collect();
    let root = tree(&repository, &parts);
    let author = Signature::new("Test", "test@example.com", &Time::new(0, 0)).unwrap();
    let oid = {
        let root = repository.find_tree(root).unwrap();
        repository
            .commit(None, &author, &author, "test", &root, &[])
            .unwrap()
    };
    (directory, repository, oid)
}

/// Every problem of the set (the workflow's, the set's, then each agent's),
/// as `(path, code)`.
fn problems(set: &DefinitionSet) -> Vec<(String, &'static str)> {
    all_problems(set)
        .into_iter()
        .map(|problem| (problem.path.clone(), problem.code.as_str()))
        .collect()
}

fn all_problems(set: &DefinitionSet) -> Vec<&DefinitionProblem> {
    let workflow = match &set.workflow {
        Some(Err(problems)) => problems.as_slice(),
        _ => &[],
    };
    let agents = set
        .agents
        .iter()
        .filter_map(|agent| agent.parsed.as_ref().err());
    workflow
        .iter()
        .chain(&set.problems)
        .chain(agents.flatten())
        .collect()
}

#[test]
fn a_tip_without_a_factory_directory_has_no_set() {
    for entries in [
        vec![("README.md", REGULAR, b"hello".to_vec())],
        vec![(".manyhands/tickets/x/ticket.md", REGULAR, b"x".to_vec())],
        // A file where the directory should be is not a definition set either.
        vec![(".manyhands/factory", REGULAR, b"x".to_vec())],
    ] {
        let (_directory, repository, tip) = commit(&entries);
        assert!(read_definition_set(&repository, tip).unwrap().is_none());
    }
}

#[test]
fn only_regular_utf8_files_within_the_limit_are_read() {
    let large = vec![b'a'; LIMIT + 1];
    // A valid agent of exactly the limit's size.
    let mut at_limit = AGENT.to_vec();
    at_limit.resize(LIMIT, b'a');
    let rows: Vec<Row<'_>> = vec![
        (
            "a regular workflow",
            vec![(WORKFLOW, REGULAR, GOOD.to_vec())],
            vec![],
            vec![(WORKFLOW, true)],
        ),
        (
            "an executable workflow",
            vec![(WORKFLOW, EXECUTABLE, GOOD.to_vec())],
            vec![(WORKFLOW, "not_regular")],
            vec![(WORKFLOW, false)],
        ),
        (
            "a symbolic link as an agent",
            vec![(
                ".manyhands/factory/agents/a.md",
                SYMLINK,
                b"../b.md".to_vec(),
            )],
            vec![
                (".manyhands/factory/agents", "workflow_missing"),
                (".manyhands/factory/agents/a.md", "not_regular"),
            ],
            vec![(".manyhands/factory/agents/a.md", false)],
        ),
        (
            "an agent over the limit",
            vec![(".manyhands/factory/agents/b.md", REGULAR, large)],
            vec![
                (".manyhands/factory/agents", "workflow_missing"),
                (".manyhands/factory/agents/b.md", "too_large"),
            ],
            vec![(".manyhands/factory/agents/b.md", false)],
        ),
        (
            "an agent at the limit",
            vec![(".manyhands/factory/agents/b.md", REGULAR, at_limit)],
            vec![(".manyhands/factory/agents", "workflow_missing")],
            vec![(".manyhands/factory/agents/b.md", true)],
        ),
        (
            "a workflow that is not UTF-8",
            vec![(WORKFLOW, REGULAR, vec![0xff, 0xfe])],
            vec![(WORKFLOW, "not_utf8")],
            vec![(WORKFLOW, false)],
        ),
        (
            "a workflow that does not parse",
            vec![(WORKFLOW, REGULAR, b"statuses = [\n".to_vec())],
            vec![(WORKFLOW, "malformed_toml")],
            vec![(WORKFLOW, true)],
        ),
        (
            "paths that are not definitions",
            vec![
                (".manyhands/factory/notes.txt", REGULAR, b"x".to_vec()),
                (".manyhands/factory/agents/x/y.md", REGULAR, b"x".to_vec()),
                (
                    ".manyhands/factory/agents/readme.txt",
                    REGULAR,
                    b"x".to_vec(),
                ),
                (".manyhands/factory/other/deep/z.md", REGULAR, b"x".to_vec()),
            ],
            vec![
                (".manyhands/factory/agents/readme.txt", "unexpected_path"),
                (".manyhands/factory/agents/x/y.md", "unexpected_path"),
                (".manyhands/factory/notes.txt", "unexpected_path"),
                (".manyhands/factory/other/deep/z.md", "unexpected_path"),
            ],
            vec![],
        ),
        (
            "agents, the workflow and a stray file, in path order",
            vec![
                (WORKFLOW, REGULAR, GOOD.to_vec()),
                (".manyhands/factory/agents/b.md", REGULAR, AGENT.to_vec()),
                (".manyhands/factory/agents/a.md", REGULAR, AGENT.to_vec()),
                (".manyhands/factory/notes.txt", REGULAR, b"x".to_vec()),
            ],
            vec![(".manyhands/factory/notes.txt", "unexpected_path")],
            vec![
                (".manyhands/factory/agents/a.md", true),
                (".manyhands/factory/agents/b.md", true),
                (WORKFLOW, true),
            ],
        ),
    ];
    for (label, entries, expected_problems, expected_files) in rows {
        let (_directory, repository, tip) = commit(&entries);
        let set = read_definition_set(&repository, tip)
            .unwrap()
            .unwrap_or_else(|| panic!("{label}: a set"));
        let found = problems(&set);
        let expected: Vec<_> = expected_problems
            .into_iter()
            .map(|(path, code)| (path.to_owned(), code))
            .collect();
        assert_eq!(found, expected, "{label}: problems");
        let files: Vec<_> = set
            .files
            .iter()
            .map(|file| {
                assert_eq!(file.bytes.is_some(), file.digest.is_some(), "{label}");
                (file.path.as_str(), file.bytes.is_some())
            })
            .collect();
        assert_eq!(files, expected_files, "{label}: files");
        // An agent file's problems are on its entry; the set holds only its own.
        for problem in &set.problems {
            assert!(
                ["unexpected_path", "workflow_missing"].contains(&problem.code.as_str()),
                "{label}: {problem:?}"
            );
        }
        for problem in all_problems(&set) {
            // Only a path that is not a definition leaves its file valid.
            assert_eq!(
                problem.code.invalidates(),
                problem.code.as_str() != "unexpected_path",
                "{label}"
            );
        }
    }
}

#[test]
fn a_file_read_carries_its_bytes_and_its_blake3_digest() {
    let (_directory, repository, tip) = commit(&[(WORKFLOW, REGULAR, GOOD.to_vec())]);
    let set = read_definition_set(&repository, tip).unwrap().unwrap();
    let [file] = set.files.as_slice() else {
        panic!("one file: {:?}", set.files);
    };
    assert_eq!(file.path, WORKFLOW);
    assert_eq!(file.bytes.as_deref(), Some(GOOD));
    let digest = file.digest.expect("a digest");
    assert_eq!(digest.to_hex(), blake3::hash(GOOD).to_hex().to_string());
    assert_eq!(digest, DefinitionDigest::of(GOOD));
    assert_eq!(digest.to_hex().len(), 64);
    // The workflow is parsed from what was read.
    assert!(matches!(set.workflow, Some(Ok(_))));
}
