//! The unified diff of a definition file.

use git2::{DiffOptions, Patch};

/// The unified diff from `old` (the approved content, or empty) at
/// `a/<path>` to `new` (the tip's content, or empty) at `b/<path>`, with three
/// lines of context (R-30). Empty when the two are equal or when Git cannot
/// make the patch.
pub fn unified_diff(path: &str, old: &[u8], new: &[u8]) -> String {
    let mut options = DiffOptions::new();
    options.context_lines(3);
    let patch = Patch::from_buffers(
        old,
        Some(path.as_ref()),
        new,
        Some(path.as_ref()),
        Some(&mut options),
    );
    let Ok(mut patch) = patch else {
        return String::new();
    };
    match patch.to_buf() {
        Ok(buffer) => String::from_utf8_lossy(&buffer).into_owned(),
        Err(_) => String::new(),
    }
}
