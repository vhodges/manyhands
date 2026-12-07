//! Names as the file systems the factory's clones live on read them: the
//! fold two names share when a case-insensitive or normalising file system
//! would keep only one, and the special fold that finds the names Git and
//! Manyhands give a meaning to.

use std::collections::HashMap;

use git2::Tree;
use icu_normalizer::ComposingNormalizerBorrowed;

/// The fold of a name (K-9): normalised to NFC, each character taken to its
/// uppercase and each result to its lowercase, normalised again, and stripped
/// of trailing dots and spaces. Per character, so that `ſ` folds as `s`, `ı`
/// as `i`, the Kelvin sign as `k`, `ß` as `ss` and a final sigma as sigma.
pub(crate) fn fold(name: &str) -> String {
    let nfc = ComposingNormalizerBorrowed::new_nfc();
    let composed = nfc.normalize(name);
    let mapped: String = composed
        .chars()
        .flat_map(char::to_uppercase)
        .flat_map(char::to_lowercase)
        .collect();
    nfc.normalize(&mapped)
        .trim_end_matches(['.', ' '])
        .to_owned()
}

/// The code points Git ignores in a name on HFS+.
fn is_ignorable(character: char) -> bool {
    matches!(
        character,
        '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}'
    )
}

/// The name as Git's file systems read it when it matters (K-9): the bytes
/// read as UTF-8 with the replacement character, the ignorable code points
/// removed, everything from the first `:` dropped, folded, and an NTFS short
/// name given as the long name it stands for: `git~1` as `.git`, the short
/// names of `.gitmodules` and `.gitattributes`, and `manyha~1` to `manyha~4`
/// as `.manyhands`. Any other name is its fold.
pub(crate) fn special_fold(name: &[u8]) -> String {
    let text = String::from_utf8_lossy(name);
    let kept: String = text
        .chars()
        .filter(|character| !is_ignorable(*character))
        .collect();
    let folded = fold(kept.split(':').next().unwrap_or(""));
    let bytes = folded.as_bytes();
    let long = if bytes == b"git~1" {
        Some(".git")
    } else if is_short_name(bytes, b"gitmodules", b"gi7eba") {
        Some(".gitmodules")
    } else if is_short_name(bytes, b"gitattributes", b"gi7d29") {
        Some(".gitattributes")
    } else if bytes.len() == 8 && bytes.starts_with(b"manyha~") && (b'1'..=b'4').contains(&bytes[7])
    {
        Some(".manyhands")
    } else {
        None
    };
    long.map_or(folded, str::to_owned)
}

/// Whether `name`, as a file system reads it, is the special name `special`
/// (`.gitattributes` or `.gitmodules`): its special fold is `special`.
pub(crate) fn is_special(name: &str, special: &str) -> bool {
    special_fold(name.as_bytes()) == special
}

/// Whether only spaces and dots are left, as libgit2's
/// `ntfs_end_of_filename` asks after a short name.
fn only_spaces_and_dots(rest: &[u8]) -> bool {
    rest.iter().all(|byte| matches!(byte, b' ' | b'.'))
}

/// Whether the lower-case `name` is an NTFS short name of the file `long`
/// (`gitmodules`): libgit2's `validate_dotgit_ntfs_generic` (`path.c:155-196`)
/// read the other way round, since it answers whether a name is valid. The
/// plain short name is the first six characters of `long`, `~` and a digit
/// from 1 to 4; the fallback short name is up to six characters of
/// `shortname_prefix` (the hashed prefix), `~` and digits, eight characters
/// in all.
fn is_short_name(name: &[u8], long: &[u8], shortname_prefix: &[u8]) -> bool {
    if name.len() >= 8
        && name[..6] == long[..6]
        && name[6] == b'~'
        && (b'1'..=b'4').contains(&name[7])
    {
        return only_spaces_and_dots(&name[8..]);
    }
    let mut saw_tilde = false;
    for index in 0..8 {
        let Some(&byte) = name.get(index) else {
            return false;
        };
        if saw_tilde {
            if !byte.is_ascii_digit() {
                return false;
            }
        } else if byte == b'~' {
            if !name
                .get(index + 1)
                .is_some_and(|next| (b'1'..=b'9').contains(next))
            {
                return false;
            }
            saw_tilde = true;
        } else if index >= 6 || !byte.is_ascii() || shortname_prefix.get(index) != Some(&byte) {
            return false;
        }
    }
    only_spaces_and_dots(&name[8..])
}

/// What rule 6 refuses in a tree's names (K-9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PathProblem {
    /// A name that is not UTF-8, as its bytes.
    NotUtf8(Vec<u8>),
    /// A root entry that is `.manyhands` to a file system and is not exactly
    /// that name.
    ManyhandsAlias(String),
    /// A root entry shaped like an NTFS short name.
    ShortName(String),
    /// Two names that fold alike, in byte order.
    FoldsAlike(String, String),
}

/// K-9 for one tree, in its order: a name that is not UTF-8; at the root, an
/// alias of `.manyhands` and a short-name shape; two names that fold alike.
/// Two paths that fold alike always meet as two entries of one tree, so
/// every tree of a commit checked once covers every path.
pub(crate) fn check_tree_names(tree: &Tree<'_>, is_root: bool) -> Result<(), PathProblem> {
    for entry in tree.iter() {
        if std::str::from_utf8(entry.name_bytes()).is_err() {
            return Err(PathProblem::NotUtf8(entry.name_bytes().to_vec()));
        }
    }
    if is_root {
        for entry in tree.iter() {
            let name = entry.name_bytes();
            let text = String::from_utf8_lossy(name);
            if name != b".manyhands" && special_fold(name) == ".manyhands" {
                return Err(PathProblem::ManyhandsAlias(text.into_owned()));
            }
            if has_short_name_shape(&text) {
                return Err(PathProblem::ShortName(text.into_owned()));
            }
        }
    }
    let mut seen: HashMap<String, Vec<u8>> = HashMap::new();
    for entry in tree.iter() {
        let name = entry.name_bytes();
        let text = String::from_utf8_lossy(name);
        if let Some(before) = seen.insert(fold(&text), name.to_vec()) {
            let (first, second) = if before.as_slice() < name {
                (before, name.to_vec())
            } else {
                (name.to_vec(), before)
            };
            return Err(PathProblem::FoldsAlike(
                String::from_utf8_lossy(&first).into_owned(),
                String::from_utf8_lossy(&second).into_owned(),
            ));
        }
    }
    Ok(())
}

/// Whether a name is one to six characters, `~` and a digit: the shape of an
/// NTFS short name, whose hashed form for `.manyhands` is not known (R-19).
fn has_short_name_shape(name: &str) -> bool {
    let mut characters = name.chars().rev();
    let digit = characters.next().is_some_and(|last| last.is_ascii_digit());
    let tilde = characters.next() == Some('~');
    let stem = characters.count();
    digit && tilde && (1..=6).contains(&stem)
}
