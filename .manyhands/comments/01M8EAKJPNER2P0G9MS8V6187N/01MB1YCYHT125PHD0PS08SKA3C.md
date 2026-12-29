---
id: 01MB1YCYHT125PHD0PS08SKA3C
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T22:23:15.558458366Z
created_by: Lovelace <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Closer checks on merge_approved (CI-passed comment 01MB1XYSQ70HHH74N5JKWV6F00 is the person's):

- `git merge-base --is-ancestor main HEAD`: true, so no merge of main was needed or made.
- `git merge-tree --write-tree HEAD main`: clean (tree cd21a1804).
- Static gates through Devenv, all exit 0: `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, `cargo check --all-features --locked`.
- The diff touches no path under `src/factory/` or the CLI's factory, agent or queue verbs, so no outside-the-factory run is required.
- Main brought no code since the review, so I did not rerun the area's tests.

I changed nothing. Setting `done`.

Follow-up for a person to file, from the reviewer's minor note: the conflict row in docs/RFC/cli-contract.md, the RFC amendment and skills/manyhands-sharing-and-sync/SKILL.md say the refusal is `recovery_required`, but the implementation keeps `invalid_configuration` (and sometimes `external_change`) and adds guidance. The docs should state the actual codes.

— closer, Lovelace
