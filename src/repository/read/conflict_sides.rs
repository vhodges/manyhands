//! Who changed a conflicted path on each side, when, and the merge base.
//!
//! Both conflict reads (`conflict show` and the local sync inspection) give
//! them, so the desktop's sheet can name each side. They are read from Git's
//! object database only: nothing here holds content.

use std::collections::HashSet;

use git2::{Commit, Oid, Repository, Sort};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::results::timestamp_string;

/// The newest change one side of a conflict made to a path since the merge
/// base.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConflictSideChangeDto {
    /// The commit's author, as `Name <email>`, as a comment's `created_by`
    /// is given.
    pub author: String,
    /// The commit's time, in UTC to the second, in `closed_at`'s format.
    pub at: String,
}

/// The merge base commit of the two sides, or `None` when they have none (or
/// Git cannot say).
pub(crate) fn merge_base(git: &Repository, local: Oid, incoming: Oid) -> Option<String> {
    git.merge_base(local, incoming)
        .ok()
        .map(|oid| oid.to_string())
}

/// The newest commit reachable from `tip` and not from `other` (the other
/// side's tip, which hides the merge base and everything the side only
/// brought in from the other) that changed `path`, as the author and the time it names. A commit changed the path
/// when its entry differs from the entry in every one of its parents, so a
/// merge that only brought in a parent's version of it did not change it.
/// `None` when no such commit exists or Git cannot say.
pub(crate) fn side_change(
    git: &Repository,
    tip: Oid,
    other: Oid,
    path: &[u8],
) -> Option<ConflictSideChangeDto> {
    let path = path_of(path)?;
    let mut walk = git.revwalk().ok()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME).ok()?;
    walk.push(tip).ok()?;
    walk.hide(other).ok()?;
    let mut seen = HashSet::new();
    for oid in walk {
        let commit = git.find_commit(oid.ok()?).ok()?;
        if !seen.insert(commit.id()) || !changed(&commit, &path)? {
            continue;
        }
        let author = commit.author();
        let at =
            timestamp_string(OffsetDateTime::from_unix_timestamp(commit.time().seconds()).ok()?)?;
        return Some(ConflictSideChangeDto {
            author: format!(
                "{} <{}>",
                String::from_utf8_lossy(author.name_bytes()),
                String::from_utf8_lossy(author.email_bytes())
            ),
            at,
        });
    }
    None
}

fn path_of(path: &[u8]) -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path)))
    }
    #[cfg(not(unix))]
    {
        Some(std::path::PathBuf::from(std::str::from_utf8(path).ok()?))
    }
}

/// Whether the commit's entry for `path` differs from every parent's (or the
/// commit has no parent and holds the path). `None` when Git cannot say.
fn changed(commit: &Commit<'_>, path: &std::path::Path) -> Option<bool> {
    let entry = |commit: &Commit<'_>| -> Option<Option<(Oid, i32)>> {
        let tree = commit.tree().ok()?;
        Some(
            tree.get_path(path)
                .ok()
                .map(|entry| (entry.id(), entry.filemode())),
        )
    };
    let own = entry(commit)?;
    if commit.parent_count() == 0 {
        return Some(own.is_some());
    }
    for parent in commit.parents() {
        if entry(&parent)? == own {
            return Some(false);
        }
    }
    Some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signature(name: &str, email: &str, seconds: i64) -> git2::Signature<'static> {
        git2::Signature::new(name, email, &git2::Time::new(seconds, 0)).unwrap()
    }

    /// Commits `files` on top of `parents`; returns the commit.
    fn commit(
        git: &Repository,
        who: (&str, &str, i64),
        files: &[(&str, &str)],
        parents: &[Oid],
    ) -> Oid {
        let parents: Vec<_> = parents
            .iter()
            .map(|p| git.find_commit(*p).unwrap())
            .collect();
        let mut tree = match parents.first() {
            Some(parent) => parent.tree().unwrap(),
            None => git
                .find_tree(git.treebuilder(None).unwrap().write().unwrap())
                .unwrap(),
        };
        for (path, text) in files {
            let blob = git.blob(text.as_bytes()).unwrap();
            let mut builder = git.treebuilder(Some(&tree)).unwrap();
            builder.insert(path, blob, 0o100644).unwrap();
            tree = git.find_tree(builder.write().unwrap()).unwrap();
        }
        let sig = signature(who.0, who.1, who.2);
        git.commit(
            None,
            &sig,
            &sig,
            "commit",
            &tree,
            &parents.iter().collect::<Vec<_>>(),
        )
        .unwrap()
    }

    fn change(name: &str, at: &str) -> Option<ConflictSideChangeDto> {
        Some(ConflictSideChangeDto {
            author: name.to_owned(),
            at: at.to_owned(),
        })
    }

    #[test]
    fn each_side_names_its_newest_change_and_the_merge_base() {
        let dir = crate::repository::path_identity::test_support::canonical_tempdir();
        let git = Repository::init(dir.path()).unwrap();
        let base = commit(
            &git,
            ("Base", "b@x", 1_000),
            &[("a.md", "base"), ("p.md", "p0")],
            &[],
        );
        // Yours: Vince, later Vince again; the path is a.md.
        let yours1 = commit(&git, ("Vince", "v@x", 2_000), &[("a.md", "mine")], &[base]);
        let yours = commit(
            &git,
            ("Vince", "v@x", 3_000),
            &[("other.md", "o")],
            &[yours1],
        );
        // Theirs: Jo changes a.md, then Kai changes another file only.
        let theirs1 = commit(
            &git,
            ("Jo Smith", "jo@x", 1_800),
            &[("a.md", "jo")],
            &[base],
        );
        let theirs = commit(&git, ("Kai", "k@x", 2_500), &[("p.md", "p1")], &[theirs1]);
        // A side whose tip merges the other: the merge takes this side's
        // a.md, so it changed nothing, and the commits it brought in are not
        // this side's.
        let merged = commit(&git, ("Merger", "m@x", 4_000), &[], &[yours, theirs]);
        // A merge that resolved a.md itself did change it.
        let resolved = commit(
            &git,
            ("Resolver", "r@x", 5_000),
            &[("a.md", "both")],
            &[yours, theirs],
        );
        let table: [(&str, Oid, &[u8], Option<ConflictSideChangeDto>); 6] = [
            (
                "two authors, yours",
                yours,
                b"a.md",
                change("Vince <v@x>", "1970-01-01T00:33:20Z"),
            ),
            (
                "two authors, theirs",
                theirs,
                b"a.md",
                change("Jo Smith <jo@x>", "1970-01-01T00:30:00Z"),
            ),
            (
                "newest change of the path",
                theirs,
                b"p.md",
                change("Kai <k@x>", "1970-01-01T00:41:40Z"),
            ),
            (
                "merge of the other side",
                merged,
                b"a.md",
                change("Vince <v@x>", "1970-01-01T00:33:20Z"),
            ),
            (
                "merge that resolved",
                resolved,
                b"a.md",
                change("Resolver <r@x>", "1970-01-01T01:23:20Z"),
            ),
            ("a path nobody changed", yours, b"zz.md", None),
        ];
        for (name, tip, path, expected) in table {
            let other = if tip == theirs { yours } else { theirs };
            assert_eq!(side_change(&git, tip, other, path), expected, "{name}");
        }
        assert_eq!(merge_base(&git, yours, theirs), Some(base.to_string()));
        assert_eq!(merge_base(&git, yours, merged), Some(yours.to_string()));
        let island = commit(&git, ("Other", "o@x", 9_000), &[("z.md", "z")], &[]);
        assert_eq!(merge_base(&git, yours, island), None);
        // Both sides by one author: the reads still give both.
        let same = commit(&git, ("Vince", "v@x", 2_100), &[("a.md", "other")], &[base]);
        assert_eq!(
            side_change(&git, same, theirs, b"a.md").map(|c| c.author),
            Some("Vince <v@x>".to_owned())
        );
        // No merge base: the whole history is the side's.
        assert_eq!(
            side_change(&git, island, yours, b"z.md").map(|c| c.author),
            Some("Other <o@x>".to_owned())
        );
    }
}
