use std::{fs, path::Path};

use super::*;

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn states(entries: &[Entry]) -> Vec<(&str, &'static str)> {
    entries
        .iter()
        .map(|entry| (entry.skill.name.as_str(), entry.state.as_str()))
        .collect()
}

#[test]
fn list_install_replace_and_compare() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    write(&source, "README.md", "not a skill");
    write(&source, "a/SKILL.md", "a");
    write(&source, "a/references/x.md", "x");
    write(&source, "b/SKILL.md", "b");
    write(&source, "no-skill-file/other.md", "ignored");

    let listed = list(&source).unwrap();
    assert_eq!(
        listed,
        [
            Skill {
                name: "a".into(),
                files: vec!["SKILL.md".into(), "references/x.md".into()]
            },
            Skill {
                name: "b".into(),
                files: vec!["SKILL.md".into()]
            },
        ]
    );

    let destination = temp.path().join("dest");
    assert_eq!(
        states(&compare(&source, &destination).unwrap()),
        [("a", "missing"), ("b", "missing")]
    );

    install(&source, &destination).unwrap();
    assert_eq!(
        states(&compare(&source, &destination).unwrap()),
        [("a", "current"), ("b", "current")]
    );

    // A changed file, an extra file and a missing file each differ; a
    // directory the source does not hold is left alone.
    write(&destination, "a/SKILL.md", "changed");
    write(&destination, "b/extra.md", "extra");
    write(&destination, "unrelated/SKILL.md", "mine");
    assert_eq!(
        states(&compare(&source, &destination).unwrap()),
        [("a", "differs"), ("b", "differs")]
    );
    fs::remove_file(destination.join("a/references/x.md")).unwrap();

    let before = install(&source, &destination).unwrap();
    assert_eq!(states(&before), [("a", "differs"), ("b", "differs")]);
    assert_eq!(
        states(&compare(&source, &destination).unwrap()),
        [("a", "current"), ("b", "current")]
    );
    assert!(!destination.join("b/extra.md").exists());
    assert_eq!(
        fs::read_to_string(destination.join("unrelated/SKILL.md")).unwrap(),
        "mine"
    );
    assert!(!destination.join(".a.installing").exists());
}

/// A sibling that looks like staging survives an install, and an installed
/// skill that holds a link differs and is replaced without following it.
#[test]
fn install_keeps_siblings_and_replaces_a_skill_holding_a_link() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("source");
    write(&source, "one/SKILL.md", "one");
    let destination = temp.path().join("dest");
    write(&destination, ".one.installing/valuable.txt", "mine");
    write(&destination, "one/SKILL.md", "old");
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        temp.path().join("nowhere"),
        destination.join("one/extra-link"),
    )
    .unwrap();

    assert_eq!(
        states(&compare(&source, &destination).unwrap()),
        [("one", "differs")]
    );
    install(&source, &destination).unwrap();
    assert_eq!(
        states(&compare(&source, &destination).unwrap()),
        [("one", "current")]
    );
    assert!(!destination.join("one/extra-link").exists());
    assert_eq!(
        fs::read_to_string(destination.join(".one.installing/valuable.txt")).unwrap(),
        "mine"
    );
    let leftovers: Vec<_> = fs::read_dir(&destination)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with(".one.installing-"))
        .collect();
    assert_eq!(leftovers, Vec::<String>::new());

    // The skill's own entry may be a file or a link: both differ, and the
    // link's target is neither followed nor changed.
    let target = temp.path().join("target");
    write(&target, "SKILL.md", "one");
    for root_is_link_to in [
        None,
        Some(target.clone()),
        Some(temp.path().join("nowhere")),
    ] {
        let destination = temp.path().join("roots");
        let _ = fs::remove_dir_all(&destination);
        fs::create_dir_all(&destination).unwrap();
        match &root_is_link_to {
            None => fs::write(destination.join("one"), "a file").unwrap(),
            #[cfg(unix)]
            Some(to) => std::os::unix::fs::symlink(to, destination.join("one")).unwrap(),
            #[cfg(not(unix))]
            Some(_) => continue,
        }
        assert_eq!(
            states(&compare(&source, &destination).unwrap()),
            [("one", "differs")]
        );
        install(&source, &destination).unwrap();
        assert!(
            !fs::symlink_metadata(destination.join("one"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(destination.join("one").is_dir());
        assert_eq!(
            states(&compare(&source, &destination).unwrap()),
            [("one", "current")]
        );
        assert_eq!(fs::read_to_string(target.join("SKILL.md")).unwrap(), "one");
    }
}

#[test]
fn harness_directories_and_default_source() {
    let project = Path::new("/p");
    let home = Path::new("/h");
    for (harness, scope, expected) in [
        (Harness::Claude, Scope::Project, "/p/.claude/skills"),
        (Harness::Claude, Scope::User, "/h/.claude/skills"),
        (Harness::Agents, Scope::Project, "/p/.agents/skills"),
        (Harness::Agents, Scope::User, "/h/.agents/skills"),
    ] {
        assert_eq!(
            harness_directory(harness, scope, project, home),
            Path::new(expected)
        );
    }

    let temp = tempfile::tempdir().unwrap();
    write(
        temp.path(),
        "checkout/skills/manyhands-overview/SKILL.md",
        "o",
    );
    write(temp.path(), "checkout/src/deep/file", "");
    write(temp.path(), "release/bin/x", "");
    write(
        temp.path(),
        "release/skills/manyhands-overview/SKILL.md",
        "o",
    );
    let checkout = temp.path().join("checkout");
    assert_eq!(
        default_source(None, &checkout.join("src/deep")),
        Some(checkout.join("skills"))
    );
    let executable = temp.path().join("release/manyhands-cli");
    assert_eq!(
        default_source(Some(&executable), temp.path()),
        Some(temp.path().join("release/skills"))
    );
    assert_eq!(default_source(None, temp.path()), None);
}

/// The installed copies this repository's agents read never drift from the
/// published set (AGENTS.md, "Published skills").
#[test]
fn installed_skills_of_this_repository_match_the_published_set() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let drifted: Vec<_> = compare(&root.join("skills"), &root.join(".agents/skills"))
        .unwrap()
        .into_iter()
        .filter(|entry| entry.state != State::Current)
        .map(|entry| entry.skill.name)
        .collect();
    assert_eq!(
        drifted,
        Vec::<String>::new(),
        "refresh with: manyhands-cli skills install --target agents --scope project --confirm"
    );
}
