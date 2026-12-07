use super::paths::{fold, special_fold};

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
