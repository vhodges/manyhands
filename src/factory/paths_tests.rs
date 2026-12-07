use git2::Oid;

use super::{
    history::{Bounds, Reader},
    history_fixture::{REGULAR, World},
    paths::{PathProblem, check_tree_names, fold, special_fold},
};

/// What two names are to a file system that folds case, normalises and drops
/// trailing dots and spaces (`fold`), and what a name is to the places Git and
/// Manyhands give a meaning to (`special_fold`): a pure table, each row a
/// name or a pair of names and the answer the fold must give.
#[test]
fn folds_and_special_folds() {
    let mut wrong = Vec::new();

    // Names that are one name to such a file system.
    let alike: [(&str, &str, &str); 13] = [
        ("case", "README", "readme"),
        ("composed and decomposed", "caf\u{e9}", "cafe\u{301}"),
        (
            "capital and small sigma",
            "\u{391}\u{3a3}",
            "\u{3b1}\u{3c3}",
        ),
        ("final sigma", "\u{3b1}\u{3c2}", "\u{391}\u{3a3}"),
        ("long s", "\u{17f}", "s"),
        ("dotless i", "\u{131}", "i"),
        ("the Kelvin sign", "\u{212a}", "k"),
        ("sharp s", "\u{df}", "ss"),
        ("a trailing dot", "a.", "a"),
        ("a trailing space", "a ", "a"),
        ("dots and spaces at the end", "a. . ", "a"),
        ("the long s in a name", "caf\u{17f}", "CAFS"),
        (
            "Greek capitals",
            "\u{391}\u{392}\u{393}",
            "\u{3b1}\u{3b2}\u{3b3}",
        ),
    ];
    for (label, a, b) in alike {
        if fold(a) != fold(b) {
            wrong.push(format!(
                "fold, {label}: {:?} and {:?}, expected them alike",
                fold(a),
                fold(b)
            ));
        }
    }

    // Names that stay two names, and the fold itself.
    let apart: [(&str, &str); 5] = [
        ("a", "b"),
        ("ab", "a"),
        ("a.b", "ab"),
        ("a b", "ab"),
        (".a", "a"),
    ];
    for (a, b) in apart {
        if fold(a) == fold(b) {
            wrong.push(format!("fold: {a:?} and {b:?} fold alike as {:?}", fold(a)));
        }
    }
    let exact: [(&str, &str); 4] = [
        ("README", "readme"),
        ("Cafe\u{301}", "caf\u{e9}"),
        ("Stra\u{df}e.", "strasse"),
        ("a.b.", "a.b"),
    ];
    for (name, expected) in exact {
        if fold(name) != expected {
            wrong.push(format!(
                "fold of {name:?}: {:?}, expected {expected:?}",
                fold(name)
            ));
        }
    }

    // A name's special fold: what it is called for the names that matter.
    let special: Vec<(&str, &[u8], &str)> = vec![
        (".git", b".git", ".git"),
        ("upper case and a dot", b".GIT.", ".git"),
        ("an ignorable code point", ".g\u{200c}it".as_bytes(), ".git"),
        ("another ignorable one", ".gi\u{feff}t".as_bytes(), ".git"),
        ("a stream", b".git::$INDEX_ALLOCATION", ".git"),
        ("a stream and a space", b".git ::$DATA", ".git"),
        ("the short name of .git", b"GIT~1", ".git"),
        ("the short name of .gitmodules", b"GITMOD~1", ".gitmodules"),
        ("its hashed name", b"gi7eba~2", ".gitmodules"),
        ("its hashed name, shortened", b"gi7eb~12", ".gitmodules"),
        (
            "the short name of .gitattributes",
            b"GITATT~1",
            ".gitattributes",
        ),
        ("its hashed name", b"gi7d29~1", ".gitattributes"),
        ("the short name of .manyhands", b"MANYHA~1", ".manyhands"),
        ("another number", b"manyha~4", ".manyhands"),
        ("a long s", ".manyhand\u{17f}".as_bytes(), ".manyhands"),
        (
            "trailing dots and a stream",
            b".GitModules. .:x",
            ".gitmodules",
        ),
        ("a name that is only its own", b"abcdef~1", "abcdef~1"),
        ("a short name past 4", b"GITMOD~5", "gitmod~5"),
        ("a short name with more after it", b"GITMOD~1x", "gitmod~1x"),
        ("its hashed name, number 1", b"gi7eba~1", ".gitmodules"),
        ("a name that is not special", b"src", "src"),
        (".gitignore", b".gitignore", ".gitignore"),
        ("a stream on another name", b"a:b", "a"),
        ("bytes that are not UTF-8", b"\xff.git", "\u{fffd}.git"),
    ];
    for (label, name, expected) in special {
        let actual = special_fold(name);
        if actual != expected {
            wrong.push(format!(
                "special fold, {label}: {:?} gave {actual:?}, expected {expected:?}",
                String::from_utf8_lossy(name)
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

const FOLDER: u32 = 0o040000;

/// A name in a tree: a file, or a folder when the flag is set.
type Name = (&'static [u8], bool);

/// A row: its label, whether the folder is the root, its names, and the
/// answer.
type Row = (&'static str, bool, Vec<Name>, Result<(), PathProblem>);

/// Rule 6's check of one tree's names (K-9): a pure table over trees written
/// with `Odb::write`. Each row names a folder's entries, whether the folder
/// is the root, and the problem it must give: names that fold alike
/// (`FoldsAlike`, in byte order), an alias or a short-name shape at the root
/// (`ManyhandsAlias` before `ShortName`, both before `FoldsAlike`), and a
/// name that is not UTF-8 first of all.
#[test]
fn tree_names() {
    let first = |name: &str| name.to_owned();
    let alike = |a: &str, b: &str| Err(PathProblem::FoldsAlike(a.to_owned(), b.to_owned()));
    let alias = |name: &str| Err(PathProblem::ManyhandsAlias(first(name)));
    let rows: Vec<Row> = vec![
        (
            "distinct names",
            true,
            vec![
                (b"README.md", false),
                (b"src", true),
                (b"docs", true),
                (b".manyhands", true),
            ],
            Ok(()),
        ),
        (
            "README and readme",
            true,
            vec![(b"README", false), (b"readme", false)],
            alike("README", "readme"),
        ),
        (
            "cafe composed and decomposed",
            true,
            vec![
                ("caf\u{e9}".as_bytes(), false),
                ("cafe\u{301}".as_bytes(), false),
            ],
            alike("cafe\u{301}", "caf\u{e9}"),
        ),
        (
            "capital and small sigma",
            true,
            vec![
                ("\u{391}\u{3a3}".as_bytes(), false),
                ("\u{3b1}\u{3c3}".as_bytes(), false),
            ],
            alike("\u{391}\u{3a3}", "\u{3b1}\u{3c3}"),
        ),
        (
            "a trailing dot",
            true,
            vec![(b"a.", false), (b"a", false)],
            alike("a", "a."),
        ),
        (
            "a trailing space",
            true,
            vec![(b"a ", false), (b"a", false)],
            alike("a", "a "),
        ),
        (
            "folders Docs and docs",
            true,
            vec![(b"Docs", true), (b"docs", true)],
            alike("Docs", "docs"),
        ),
        (
            "folders below the root are judged alike",
            false,
            vec![(b"Docs", true), (b"docs", true)],
            alike("Docs", "docs"),
        ),
        (
            "sharp s and ss",
            true,
            vec![("\u{df}".as_bytes(), false), (b"ss", false)],
            alike("ss", "\u{df}"),
        ),
        (
            "an upper-case alias beside .manyhands",
            true,
            vec![(b".manyhands", true), (b".Manyhands", true)],
            alias(".Manyhands"),
        ),
        (
            "a trailing dot after .manyhands",
            true,
            vec![(b".manyhands", true), (b".manyhands.", true)],
            alias(".manyhands."),
        ),
        (
            "the short name MANYHA~1",
            true,
            vec![(b".manyhands", true), (b"MANYHA~1", true)],
            alias("MANYHA~1"),
        ),
        (
            "a long s in .manyhands beside .manyhands",
            true,
            vec![
                (b".manyhands", true),
                ("\u{2e}manyhand\u{17f}".as_bytes(), true),
            ],
            alias(".manyhand\u{17f}"),
        ),
        (
            "an alias below the root",
            false,
            vec![(b".Manyhands", true)],
            Ok(()),
        ),
        (
            "ABCDEF~1 at the root",
            true,
            vec![(b"ABCDEF~1", false)],
            Err(PathProblem::ShortName(first("ABCDEF~1"))),
        ),
        (
            "abcdef~1 at the root",
            true,
            vec![(b"abcdef~1", false)],
            Err(PathProblem::ShortName(first("abcdef~1"))),
        ),
        (
            "a short name of one character at the root",
            true,
            vec![(b"a~1", true)],
            Err(PathProblem::ShortName(first("a~1"))),
        ),
        (
            "abcdef~1 in a subfolder",
            false,
            vec![(b"abcdef~1", false)],
            Ok(()),
        ),
        (
            "a seven-character stem at the root",
            true,
            vec![(b"abcdefg~1", false)],
            Ok(()),
        ),
        (
            "MA1B2~10 at the root",
            true,
            vec![(b"MA1B2~10", false)],
            Err(PathProblem::ShortName(first("MA1B2~10"))),
        ),
        (
            "a short name of several digits with trailing dots at the root",
            true,
            vec![(b"MA1B2~10.. ", false)],
            Err(PathProblem::ShortName(first("MA1B2~10.. "))),
        ),
        (
            "a nine-character name with two digits after the tilde",
            true,
            vec![(b"abcdef~12", false)],
            Ok(()),
        ),
        (
            "a short-name shape followed by more",
            true,
            vec![(b"abc~1x", false)],
            Ok(()),
        ),
        (
            "a name that is not UTF-8",
            true,
            vec![(b"caf\xe9", false)],
            Err(PathProblem::NotUtf8(b"caf\xe9".to_vec())),
        ),
        (
            "a name that is not UTF-8 before an alias and a fold",
            true,
            vec![
                (b".manyhands", true),
                (b".Manyhands", true),
                (b"x\xff", false),
                (b"README", false),
                (b"readme", false),
            ],
            Err(PathProblem::NotUtf8(b"x\xff".to_vec())),
        ),
        (
            "an alias before a short name and a fold",
            true,
            vec![
                (b".manyhands", true),
                (b".Manyhands", true),
                (b"ABCDEF~1", false),
                (b"README", false),
                (b"readme", false),
            ],
            alias(".Manyhands"),
        ),
        (
            "a short name before a fold",
            true,
            vec![(b"ABCDEF~1", false), (b"README", false), (b"readme", false)],
            Err(PathProblem::ShortName(first("ABCDEF~1"))),
        ),
    ];
    let mut wrong = Vec::new();
    for (label, is_root, names, expected) in rows {
        let world = World::new();
        let blob = world.repository.blob(b"content").unwrap();
        let folder = world.raw_tree(&[], true);
        let entries: Vec<(&[u8], u32, Oid)> = names
            .iter()
            .map(|(name, is_folder)| {
                if *is_folder {
                    (*name, FOLDER, folder)
                } else {
                    (*name, REGULAR, blob)
                }
            })
            .collect();
        let tree = world.raw_tree(&entries, true);
        let repository = world.reopen();
        let reader = Reader::new(&repository, Bounds::DEFAULT);
        let tree = reader.tree(tree).expect("a valid tree");
        let actual = check_tree_names(&tree, is_root);
        if actual != expected {
            wrong.push(format!("{label}: {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
