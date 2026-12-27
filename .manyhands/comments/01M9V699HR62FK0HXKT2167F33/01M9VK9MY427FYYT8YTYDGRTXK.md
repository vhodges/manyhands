---
id: 01M9VK9MY427FYYT8YTYDGRTXK
item_id: 01M9V699HR62FK0HXKT2167F33
created_at: 2026-12-15T00:58:04.656667876Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready (commit `ad0b35aa`, main `0438b4b8` merged in). `devenv.yaml`'s `manyhands` input moves from `19fe891d` to `eb64075a`, the main commit Wave 07 Cycle 08b's full suite ran on (7,464 libtest and 1,535 SSH cases passed; five desktop tests known to fail under load, each passing alone). `devenv update manyhands` changed only that input in `devenv.lock` (`rev`, `narHash`, `lastModified`). `.manyhands/factory/agents/implementer.md` gains `take_status: implementing`; both copies of the manyhands-factory skill quote it (and name it in the agent table), identical; `factory::project_tests` pins it (only the implementer has a take status).

Checks: the Devenv shell built the new pin, `/nix/store/4gazbhn26rfy7s2izd595d22x4a3adbx-manyhands-cli-0.2.2` (254 s), which knows `take_status`; `cargo test --all-features --locked --lib factory::project_tests::` 1 passed; `cargo fmt --check`, `cargo check --all-features --locked` and `cargo clippy --all-targets --all-features --locked -- -D warnings` clean. Outside the factory, as AGENTS.md asks for `src/factory/`.

After the close (the factory stays stopped until then): the owner pulls deckhand's `~/manyhands` checkout, restarts `factory run` (its Devenv shell builds the new pin), and approves the implementer's new digest from `factory approve`. Then the first implementer run shows its ticket at `implementing` in a person's clone while it runs.