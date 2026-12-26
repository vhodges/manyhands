---
id: 01MAQG3JG5FJJM9120FPQPM42A
item_id: 01MA4SHXTFRG03F64CPYF9ZBJE
created_at: 2026-12-25T21:01:02.472677572Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the second review. `without_fixture_paths` (tests/cli/authoring_exits.rs) now also removes each fixture root's JSON-escaped spelling (via serde_json), so a backslash in a root (e.g. `/tmp/hopper-\qx`, or a Windows path) no longer matches `qx` in serialized stdout. The deterministic test `fixture_paths_that_spell_the_initials_sentinel_are_not_leaks` gained a case with `C:\tmp\qx-run\repo` in serialized JSON, and checks a real `qx` outside the root is still found. Product code unchanged.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo test --all-features --locked --test cli authoring_exits::` with TMPDIR=`/tmp/hopper-\qx`: 16 passed, including no_c3_verb_echoes_a_sentinel. fmt --check, clippy --all-targets --all-features -D warnings, check --all-features, check-toolchain.sh, check-cli-no-gpui.sh: clean. `cargo test --locked --test e2e`: 5 passed. No sandbox tests in the area.

— implementer, Hopper
