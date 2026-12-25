---
id: 01M9RTAN2860AW34FHECABYPRY
item_id: 01M8QCNPZKYDYKN2QZCFR3GBGB
created_at: 2026-12-13T23:03:10.600327028Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Commit 08eefee7.

Change: `forge::recognise` (src/forge.rs) now recognises `ssh.bitbucket.org` and `altssh.bitbucket.org` (Bitbucket Cloud), `ssh.github.com` (GitHub) and `altssh.gitlab.com` (GitLab) as their cloud forge with no `[forge]` table. Web address and path rules are unchanged, so the link, `default_integration` (repo enable) and the desktop preset follow, as they all read `recognise`. docs/RFC/pull-request-mode.md line 123 lists the new hosts.

Tests: extended the table in `forge::tests::recognition_and_default_mode` (new hosts, including `ssh://…:443`) and `forge::tests::pull_request_urls` (link built per new host on the cloud web address). Library unit tests only, no SSH case.

Evidence (all via devenv, MANYHANDS_REQUIRE_SANDBOX=0):
- `cargo fmt --check`: clean (after `cargo fmt`).
- `cargo check --all-features --locked`: ok.
- `cargo clippy --all-targets --all-features --locked -- -D warnings`: ok.
- `cargo test --all-features --locked --lib forge::`: 4 passed.
- `cargo test --all-features --locked --lib pull_request`: 135 passed.
- Not run: the whole fast tier (the full `--lib` run exceeded my 15-minute budget and was stopped) and the SSH tier. The change touches only `src/forge.rs` host matching, not the SSH paths in AGENTS.md's table.

Next: review.

— implementer, implementer, Hopper
