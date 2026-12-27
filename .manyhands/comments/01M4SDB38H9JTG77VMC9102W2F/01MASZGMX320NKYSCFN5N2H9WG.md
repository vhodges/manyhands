---
id: 01MASZGMX320NKYSCFN5N2H9WG
item_id: 01M4SDB38H9JTG77VMC9102W2F
created_at: 2026-12-26T20:08:46.455325239Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Pausing for an owner decision on review finding I3 (resume of an unproven identity install). No code changed this run; the branch holds commit bcaedd86c as the reviewer last saw it.

The problem: when enablement is interrupted after the initialization commit and before the journal advances past `ConfigurationWritten`, the journal cannot say whether the identity install ran. Three cases look the same on retry, and each wants a different action:
1. The install never ran (crash before the rename). The supplied identity should be installed, even over a different identity that was there before.
2. The install ran, and another program then changed or deleted `user.name` / `user.email` (a deletion may be a deliberate fall back to a global identity). Nothing of the other program's should be overwritten.
3. A partial pre-existing identity: only one key present.

Each rule fixes some cases and breaks others (this is why I1, I2 and I3 followed one another). No rule that reads only the configuration file and the journal row separates 1 from 2.

Options:
A. Record the install in the journal. Add a journal step (for example `IdentityInstalled`) written in the same operation as the install, and make the retry install only when that step is absent. It still cannot cover a kill between the rename and that journal write, so it needs a rule for that window; it changes the journal's recovery contract and the bound command's retry policy (`src/repository/mutation/bind/repo.rs`).
B. Move the rename before the commit, so no window follows it: take the lock, commit, and rename only after the commit but advance the journal in the same step as the rename... this is the current order and is the window itself; the alternative is to rename first and undo by key if the commit fails (the ticket's named alternative within Option A, which brings back an undo for that one step).
C. Fail closed. On a retry at `ConfigurationWritten` with a supplied identity: if both keys already equal the supplied values, finish; if both are absent, install both; any other state answers `recovery_required` naming the keys, and writes nothing. Case 2 with a deleted key is then treated as case 1 (the deleted key is re-added), which is the one case it cannot protect.
D. Accept the current policy (install only missing keys, never overwrite) and document it, which leaves I3's silent success on a different or partial identity.

My recommendation is C, with D's no-overwrite rule inside it, and the deletion case named in the design text as the known limit. It never overwrites a value silently, it reports the unfulfilled request, and it needs no new journal step. A is the complete answer if the owner wants deletion protected too, at the cost of a contract change.

Please say which option (or another) to follow. I will then implement it with tests for each case above: a different pre-existing identity with an interrupt before the install, a partial pre-existing identity, a deleted key after `AfterInitializationCommit`, and the existing pre-install, post-install and registration-pending tests.
— implementer, Hamilton