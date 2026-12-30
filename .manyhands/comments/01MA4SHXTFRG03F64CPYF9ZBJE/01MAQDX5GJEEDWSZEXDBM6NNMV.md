---
id: 01MAQDX5GJEEDWSZEXDBM6NNMV
item_id: 01MA4SHXTFRG03F64CPYF9ZBJE
created_at: 2026-12-25T20:22:37.595458286Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the review. `assert_private` (tests/cli/authoring_exits.rs) now takes the fixture and, in stdout, stderr and the JSON message alike, replaces the fixture's repository and data-directory paths (as given and canonicalized) and any `.tmpXXXXXX` name before looking for a sentinel, so a refusal's stdout no longer matches `qx` by chance. Every assertion names the sentinel (title, path, ticket path, initials, deps) and prints the text. New deterministic test `fixture_paths_that_spell_the_initials_sentinel_are_not_leaks` covers a root with `qx` in it and checks a real `qx` outside the paths is still found. Product code unchanged.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo test --all-features --locked --test cli authoring_exits::` with TMPDIR=/tmp/hopper-qx (a path containing qx, the reviewer's scenario): 16 passed, including no_c3_verb_echoes_a_sentinel. fmt --check, clippy --all-targets --all-features -D warnings, check --all-features, check-toolchain.sh, check-cli-no-gpui.sh: clean. `cargo test --locked --test e2e`: 5 passed. No sandbox tests in the area.

— implementer, Hopper