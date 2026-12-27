---
id: 01M9QY9VR34976Y7FEBJHBNHXP
item_id: 01M9QXCBJHWZWHWNPPBQB7XQHB
created_at: 2026-12-13T14:53:27.48633575Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-13. Branch at 510f4e7f (published), cut from main ea5d85c0. Three commits:

1. 19fe891d: `imported_login` (a JSON object, or a non-empty list whose entries are all objects) used at sign-in (`src/factory/login.rs`, an empty list refused as "the sign-in stored no credential") and in `KeptLogin::read` (which `factory check` and the run's prepare use); named edits E-2 and E-3 (Cycle 08b's decision 22); a dated RFC amendment after the Workers section's last.
2. 921a646f: `devenv.yaml`'s `manyhands` input moves from cbdee0e4 to 19fe891d; `devenv.lock` changes that revision only; the Devenv shell's `manyhands-cli` is /nix/store/2q5yncsd6dmfdzfpl8j2qm0gj3qzd990-manyhands-cli-0.2.2, which holds the new refusal text (the old pin does not).
3. 510f4e7f: a test comment corrected (from the review).

Checks (Cycle 08b's decision 23): red first (`the_host_keeps_what_it_redacts` refused the list shape; `the_login_is_kept` errored at the list's sign-in), then `factory::login_tests::` 5 passed (1 ignored, by hand) and the binary's `login_answers_each_case_of_its_design` passed; `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings` and `cargo check --all-features --locked` clean. The fast tier was not run (decision 23); Cycle 08b's full suite runs after its last merge.

Independent review (Sonnet): no Blocking or Important; Minor: a stale test comment (fixed in 3), and a non-credential list is pinned through `KeptLogin::read` but not at sign-in (both call the same function; left). Not verifiable from the code: that OpenCode's `auth import` takes the list it exports; the first real reviewer run shows it.

Asks the owner: approve, then `ticket close`. Then, at deckhand's terminal: `git pull` in ~/manyhands, leave and re-enter `devenv shell`, and `manyhands-cli factory login --harness opencode` again.