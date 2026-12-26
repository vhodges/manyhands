---
id: 01MASFYP0572GV50GG64EHSN4V
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T15:36:48.897626308Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: 1c038fd7 (main already holds the identity writer: `LocalConfigEdit`/`ConfigLock` in `src/repository/bridges/identity.rs`, so ticket Option A is available without B as interim).

Plan (Option A, lock held across the commit, nothing restored):
1. Test first: a failing enablement with a supplied identity while another writer changes `.git/config` (via the FailurePoint hook) must keep that change; a held `config.lock` must answer `repository_busy` and leave the file; a successful enablement keeps the file's mode.
2. In `enable_recorded`, replace the `local_config_before` snapshot and `write_local_identity` (two `set_str` on the live file) by `LocalConfigEdit::begin` before the first write, `set_str` of both keys in its private copy, and `install()` right after the initialization commit succeeds and before the `InitializationCommitted` journal step.
3. Drop the `.git/config` restore from `restore_enablement` (and its `identity` failure slot); a failed enablement never touched the file, and the dropped edit removes `config.lock`.
4. If `install` fails after the commit, the error is returned with no rollback (the commit is authoritative); the journal row stays pending, so a retry resumes.
5. Not in scope (to a follow-up, named in my last comment): `.git/info/exclude` whole-file restore, `add_remote`/`remove_remote` busy mapping, moving `committing_identity` to the shared writer, design text.

Acceptance to test: no loss of a concurrent change on failure → new unit test in `repository` tests; busy on a held lock → new unit test; byte-identical file after failure → existing rollback tests unchanged; mode kept → new unit test (Unix).
— implementer, Hamilton
