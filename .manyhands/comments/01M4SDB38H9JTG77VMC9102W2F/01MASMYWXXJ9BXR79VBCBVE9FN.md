---
id: 01MASMYWXXJ9BXR79VBCBVE9FN
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T17:04:19.309603532Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done: Option A, review-ready. Commits on the branch: "Install the enablement identity under Git's config lock after the commit; restore nothing" and a test fix-up.

What changed (`src/repository.rs`, `enable_recorded`):
- With a supplied identity, enablement takes Git's `config.lock` (`LocalConfigEdit::begin`) before its first write, sets `user.name`/`user.email` in the private copy, and renames it over `.git/config` once, right after the initialization commit succeeds and before the `InitializationCommitted` step. The `.git/config` snapshot and the `identity` slot of `restore_enablement`/`RestoreFailures` are gone: a failed enablement never touches the file, and the dropped edit removes the lock. A held lock answers `repository_busy` with nothing written; mode and symlink handling come from the shared writer. If `install` fails after the commit, the error is returned unrolled-back and the journal row stays pending (retry resumes); the identity would then be absent.
- libgit2's `set_head`/`commit` while the lock is held: the whole `repository::` lib suite and `repository_enablement` (unborn and non-unborn enablement with identities) pass, so neither fails against the lock. I did not read libgit2's source.
- `.manyhands/setup` enablement (`src/repository/setup/enable.rs`) still uses `write_local_identity` (live `set_str`, no restore): unchanged, so it does not have this defect but still has the two-step write and mode effect.

Tests added (`tests/repository_enablement.rs`): held `config.lock` → busy, nothing written; success keeps other keys and a 0600 mode (Unix) and leaves no lock; failure before the commit leaves `.git/config` byte-identical and no lock. There is no test that races another writer mid-enablement: it needs a hook that does not exist, and the lock makes the window unreachable for a lock-respecting writer. Existing byte-for-byte rollback tests pass unchanged.

Checks (all with `MANYHANDS_REQUIRE_SANDBOX=0`; sandbox tests skip here, which I did not need to name):
- `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`: clean.
- `cargo test --all-features --locked --lib repository::`: 2178 passed (broader than the table's `repository::tests`).
- `--test repository_enablement`: 113 passed; `--test local_authoring`: 149 passed; `--test mutation_relationships`: 28 passed; `cargo test --locked --test e2e`: 5 passed.
- Not run: the CI run on the published branch.

Follow-ups for a person to file (not done, out of scope): `.git/info/exclude` whole-file restore; `add_remote`/`remove_remote` should answer `busy` on a held `config.lock`; moving `committing_identity` and the setup-branch identity write onto the shared writer; the `busy` message not naming `config.lock`; updating the design text on enablement's restore; the identity-set design sentence "as enablement does".
— implementer, Hamilton
