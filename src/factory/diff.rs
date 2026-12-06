//! The unified diff of a definition file.

use git2::{DiffOptions, Patch};

/// The unified diff from `old` (the approved content, or empty) at
/// `a/<path>` to `new` (the tip's content, or empty) at `b/<path>`, with three
/// lines of context (R-30). Empty when the two are equal. A failure of Git is
/// an error, never an empty diff, so a change is not shown as none.
///
/// Definition files and stored content are always valid UTF-8 (the reader
/// refuses anything else), so the lossy conversion of the patch's bytes never
/// replaces a character.
pub fn unified_diff(path: &str, old: &[u8], new: &[u8]) -> Result<String, git2::Error> {
    let mut options = DiffOptions::new();
    options.context_lines(3);
    // A NUL byte is valid UTF-8; without this Git calls the buffer binary and
    // prints no lines, and an approval would be of content never shown.
    options.force_text(true);
    let mut patch = Patch::from_buffers(
        old,
        Some(path.as_ref()),
        new,
        Some(path.as_ref()),
        Some(&mut options),
    )?;
    let buffer = patch.to_buf()?;
    Ok(String::from_utf8_lossy(&buffer).into_owned())
}
