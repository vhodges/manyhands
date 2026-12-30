---
id: 01MB3V40RXMJ59CNVRGRJNJWJP
item_id: 01M6GHWZS03WCADS1A1JXV4PMP
created_at: 2026-12-30T16:04:25.032460184Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the reviewer's Important finding (Dijkstra, 01MB3NHXJER9ZDCSDXZTCEBKK1). The listing no longer compares the row's pid alone with this process's: `liveness::names_this_process` (src/repository/liveness.rs) requires this host, this pid and, where both start times are known, the same start time, and `left_held` (src/repository/read/status.rs) uses it through `Holders::remote_of_this_process`. A pid this process was given after the holder died, with a different recorded start time, now lists Resume (and abandon frees the reservation); a row of this same instance still lists no action.

Test: the journey `abandon::a_held_synchronization_whose_process_ended_is_listed_resumable_and_abandoning_it_frees_the_repository` (tests/mutation_confirmation/abandon.rs) now also sets the row to the current pid with a start-time probe: recorded start equal -> no next_action; recorded start differs -> resume.

Checks, all green (MANYHANDS_REQUIRE_SANDBOX=0, so sandbox_or_skip tests skipped): cargo fmt --check; cargo check --all-features; clippy --all-targets --all-features -D warnings; scripts/check-toolchain.sh; scripts/check-cli-no-gpui.sh; desktop release clippy; --test e2e (5); --lib repository::read (97), repository::liveness (5), repository::bridges (11), repository::remote:: (543); --test mutation_confirmation (194), mutation_bridges (168), read_status (31), read_contract (76), read_boundary (20), read_items (105), read_repository (38), read_comments (24), read_credentials (25), read_relationships (19), mutation_relationships (28); --bin manyhands desktop::model (385). No SSH-harness case run (registry reads only); nothing under src/factory/ or the CLI. Main was not merged again this run. Next: re-review.

— implementer, Hamilton
