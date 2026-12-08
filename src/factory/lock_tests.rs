#![cfg(unix)]

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Command;

use super::{FactoryLock, LockError, lock_held};

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

const UMASK_CHILD: &str = "MANYHANDS_LOCK_TEST_UMASK_CHILD";

#[test]
fn one_holder_at_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("factory.lock");

    if std::env::var_os(UMASK_CHILD).is_some() {
        // Run again under a umask that removes the group and other read bits:
        // the lock file is still created read-only for everyone.
        let _lock = FactoryLock::acquire(&path).unwrap();
        assert_eq!(mode(&path), 0o444);
        return;
    }

    // Absent: no holder, and asking does not create the file.
    assert_eq!(lock_held(&path), Ok(false));
    assert!(!path.exists());

    let first = FactoryLock::acquire(&path).unwrap();
    assert_eq!(mode(&path), 0o444);
    assert_eq!(
        FactoryLock::acquire(&path).unwrap_err(),
        LockError::Held,
        "a second open file description in this process is refused"
    );
    assert_eq!(lock_held(&path), Ok(true));
    drop(first);
    assert_eq!(lock_held(&path), Ok(false));
    assert!(path.exists());

    // A file made beforehand with mode 0444 is locked as it is.
    let before = dir.path().join("before.lock");
    fs::write(&before, b"keep").unwrap();
    fs::set_permissions(&before, fs::Permissions::from_mode(0o444)).unwrap();
    let held = FactoryLock::acquire(&before).unwrap();
    assert_eq!(mode(&before), 0o444);
    assert_eq!(fs::read(&before).unwrap(), b"keep");
    assert_eq!(FactoryLock::acquire(&before).unwrap_err(), LockError::Held);
    drop(held);
    assert!(FactoryLock::acquire(&before).is_ok());

    // The same test again, in a child under umask 077 (no `unsafe` needed to
    // change this process's own umask).
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg("umask 077; exec \"$0\" --exact factory::lock_tests::one_holder_at_a_time")
        .arg(std::env::current_exe().unwrap())
        .env(UMASK_CHILD, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    // A renamed test would run nothing and still exit 0.
    assert!(stdout.contains("1 passed"), "{stdout}\n{stderr}");
}

#[test]
fn a_link_fifo_or_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::write(&target, b"untouched").unwrap();

    let link = dir.path().join("link");
    symlink(&target, &link).unwrap();
    let dangling = dir.path().join("dangling");
    symlink(dir.path().join("nowhere"), &dangling).unwrap();
    let fifo = dir.path().join("fifo");
    assert!(
        Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let folder = dir.path().join("folder");
    fs::create_dir(&folder).unwrap();

    for path in [&link, &dangling, &fifo, &folder] {
        let refused = FactoryLock::acquire(path).unwrap_err();
        assert!(
            matches!(refused, LockError::NotRegular | LockError::Io(_)),
            "{path:?} answered {refused:?}"
        );
        let asked = lock_held(path).unwrap_err();
        assert!(
            matches!(asked, LockError::NotRegular | LockError::Io(_)),
            "{path:?} answered {asked:?}"
        );
    }

    assert_eq!(fs::read(&target).unwrap(), b"untouched");
    assert!(!dir.path().join("nowhere").exists());
    assert!(
        fs::symlink_metadata(&dangling)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn a_replaced_lock_file_is_noticed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("factory.lock");
    let lock = FactoryLock::acquire(&path).unwrap();
    assert!(lock.still_held());

    let held_inode = fs::metadata(&path).unwrap().ino();
    fs::remove_file(&path).unwrap();
    assert!(!lock.still_held());

    // Created again, it is another file: the held one keeps its inode alive.
    let other = FactoryLock::acquire(&path).unwrap();
    assert_ne!(fs::metadata(&path).unwrap().ino(), held_inode);
    assert!(!lock.still_held());
    assert!(other.still_held());
}
