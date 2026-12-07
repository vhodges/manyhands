//! Names as the file systems the factory's clones live on read them: the
//! fold two names share when a case-insensitive or normalising file system
//! would keep only one, and the special fold that finds the names Git and
//! Manyhands give a meaning to.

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
