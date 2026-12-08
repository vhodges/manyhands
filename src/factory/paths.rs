//! Names as the file systems the factory's clones live on read them: the
//! fold two names share when a case-insensitive or normalising file system
//! would keep only one, and the special fold that finds the names Git and
//! Manyhands give a meaning to.

use std::{collections::HashMap, fmt};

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

/// Whether `character` is a Unicode format character (general category `Cf`),
/// among them the bidirectional controls (U+202A to U+202E, U+2066 to U+2069,
/// U+200E, U+200F, U+061C) that make a path read in another order than it is
/// in.
pub(crate) fn is_format(character: char) -> bool {
    matches!(
        u32::from(character),
        0x00AD
            | 0x0600..=0x0605
            | 0x061C
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
            | 0x110BD
            | 0x110CD
            | 0x13430..=0x1343F
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0001
            | 0xE0020..=0xE007F
    )
}

/// Whether `character` may not be shown as it is in a refusal's text: a
/// control character, a line or paragraph separator (U+2028, U+2029), or a
/// format character ([`is_format`]).
pub(crate) fn is_hidden(character: char) -> bool {
    character.is_control() || matches!(character, '\u{2028}' | '\u{2029}') || is_format(character)
}

/// Whether `character` hides text in a definition file (R-6), so that a
/// person who approves the file cannot see what the agent will read: the
/// format characters ([`is_format`]), the variation selectors (U+FE00 to
/// U+FE0F, U+E0100 to U+E01EF), U+180B to U+180D and U+180F, and the Hangul
/// fillers (U+115F, U+1160, U+3164, U+FFA0).
pub(crate) fn is_definition_hidden(character: char) -> bool {
    is_format(character)
        || matches!(
            u32::from(character),
            0x115F | 0x1160 | 0x180B..=0x180D | 0x180F | 0x3164 | 0xFE00..=0xFE0F | 0xFFA0
                | 0xE0100..=0xE01EF
        )
}

/// Writes `text` for an operator to read, a worker-chosen path or ref name:
/// every character [`is_hidden`] says is escaped as Rust escapes it
/// (`\u{202e}`), the rest as they are.
pub(crate) fn write_escaped(formatter: &mut fmt::Formatter<'_>, text: &str) -> fmt::Result {
    for character in text.chars() {
        if is_hidden(character) {
            write!(formatter, "{}", character.escape_default())?;
        } else {
            write!(formatter, "{character}")?;
        }
    }
    Ok(())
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

/// Whether a name has the shape of an NTFS short name, whose hashed form for
/// `.manyhands` is not known (R-19): one to six characters, `~` and digits, in
/// eight characters at most, with only spaces and dots after. This is the
/// shape libgit2's `validate_dotgit_ntfs_generic` (`path.c:155-196`) takes for
/// a fallback short name, which has the digits that follow a hash collision
/// beside a single one (`MA1B2~10`); a digit `0` first is refused too, as it
/// always was.
fn has_short_name_shape(name: &str) -> bool {
    let name = name.trim_end_matches(['.', ' ']);
    let digits = name.chars().rev().take_while(char::is_ascii_digit).count();
    let Some(stem) = name[..name.len() - digits].strip_suffix('~') else {
        return false;
    };
    let stem = stem.chars().count();
    digits > 0 && (1..=6).contains(&stem) && stem + 1 + digits <= 8
}

/// The paths of CI configuration, by their first parts, that an agent may not
/// change (owner decision 17): a run's branch is published before any review,
/// and a forge that runs the CI definitions of a pushed branch would run the
/// agent's with the repository's secrets and a write token. Each entry is the
/// parts a path begins with, folded as [`special_fold`] folds a name, so every
/// part is lower case; a path that begins with all of an entry's parts is one.
pub(crate) const CI_PATHS: &[&[&str]] = &[
    &[".github", "workflows"],
    &[".github", "actions"],
    &[".gitlab-ci.yml"],
    &[".circleci"],
    &[".buildkite"],
    &["azure-pipelines.yml"],
    &["jenkinsfile"],
    &[".travis.yml"],
    &[".gitlab"],
    &["bitbucket-pipelines.yml"],
    &[".drone.yml"],
    &[".woodpecker.yml"],
    &[".woodpecker.yaml"],
    &[".woodpecker"],
    &[".gitea", "workflows"],
    &[".forgejo", "workflows"],
    &["buildkite.yml"],
    &["buildkite.yaml"],
    &["buildkite.json"],
    &[".build.yml"],
    &[".builds"],
    &["appveyor.yml"],
    &[".appveyor.yml"],
    &[".cirrus.yml"],
    &["azure-pipelines.yaml"],
    &[".azure-pipelines"],
];

/// Whether the root entry `name` is the first part of a CI path
/// ([`CI_PATHS`]), as a file system reads it: the entries of [`CI_PATHS`]
/// that begin with it.
pub(crate) fn ci_paths_of(name: &[u8]) -> Vec<&'static [&'static str]> {
    let folded = special_fold(name);
    CI_PATHS
        .iter()
        .copied()
        .filter(|parts| parts[0] == folded)
        .collect()
}

/// Whether the entry `name`, below a root entry whose CI paths are `paths`
/// (from [`ci_paths_of`]), is the second part of one of them.
pub(crate) fn is_ci_second(paths: &[&[&str]], name: &[u8]) -> bool {
    let folded = special_fold(name);
    paths
        .iter()
        .any(|parts| parts.get(1) == Some(&folded.as_str()))
}

/// The second parts of the CI paths that begin with `first` ([`CI_PATHS`]),
/// as a set: bit `i` stands for the second part of `CI_PATHS[i]`, at the
/// entry where it first appears. Root names whose sets are equal read the
/// same entries of a folder as CI paths: `.gitea` and `.forgejo` read
/// `workflows`, `.github` reads `workflows` and `actions`.
pub(crate) fn ci_seconds(first: &str) -> u64 {
    CI_PATHS
        .iter()
        .filter(|parts| parts.len() == 2 && parts[0] == first)
        .filter_map(|parts| {
            CI_PATHS
                .iter()
                .position(|other| other.get(1) == Some(&parts[1]))
        })
        .fold(0, |set, index| set | 1 << index)
}

// `ci_seconds` gives each entry of `CI_PATHS` one bit of a `u64`.
const _: () = assert!(CI_PATHS.len() <= 64);

/// Whether `path` is CI configuration (owner decision 17): it begins, as a
/// file system reads its parts, with one of [`CI_PATHS`].
pub(crate) fn is_ci_path(path: &[u8]) -> bool {
    let mut parts = path.split(|byte| *byte == b'/');
    let paths = ci_paths_of(parts.next().unwrap_or_default());
    if paths.iter().any(|parts| parts.len() == 1) {
        return true;
    }
    !paths.is_empty()
        && parts
            .next()
            .is_some_and(|second| is_ci_second(&paths, second))
}
