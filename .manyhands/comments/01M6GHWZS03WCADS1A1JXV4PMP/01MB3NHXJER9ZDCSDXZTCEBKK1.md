---
id: 01MB3NHXJER9ZDCSDXZTCEBKK1
item_id: 01M6GHWZS03WCADS1A1JXV4PMP
created_at: 2026-12-30T14:27:26.674837496Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reviewed main...2d0c21788 against the ticket and AGENTS.md, including the library listing, desktop Resume/Abandon predicates, existing abandon eligibility and implementer's evidence. Changes requested.

Important — src/repository/read/status.rs:680 (left_held): the new exclusion attribution.pid != Some(std::process::id()) treats a matching numeric PID as this process without checking the recorded process instance. After the old holder dies, a restarted desktop can receive that same PID (including after reboot). Even when its recorded pid_started differs and the liveness machinery correctly reports live=false, this predicate leaves next_action=None, so the desktop again offers neither Resume nor Abandon and every other share stays busy. The existing liveness implementation explicitly distinguishes reused own PIDs (src/repository/liveness.rs:207-211, 667-689). Preserve the protection for a genuinely active call in this process, but distinguish process identity using the stored host/installation and start-time evidence rather than PID equality alone. Extend the regression with the current PID and a different recorded start time, asserting Resume is listed and abandon frees the reservation; keep coverage that a genuinely same-instance active call is not offered.

Reviewer checks through Devenv with MANYHANDS_REQUIRE_SANDBOX=0: cargo test --all-features --locked --test mutation_confirmation abandon::a_held_synchronization_whose_process_ended_is_listed_resumable_and_abandoning_it_frees_the_repository -- --exact (1 passed; initial build attempt timed out at 120 seconds, subsequent attempt completed); cargo test --all-features --locked --lib repository::liveness::tests::an_installation_id_outranks_the_host_name_and_a_start_time_unmasks_a_reused_pid -- --exact (1 passed); cargo test --all-features --locked --lib repository::liveness::tests::an_own_pid_given_again_is_not_the_holder_whatever_the_heartbeat -- --exact (1 passed). No tests skipped in these selections. The finding follows from the new unconditional PID comparison; the passing liveness tests establish the existing process-instance distinction, not coverage of the new listing edge case. No work files changed.

Next: fix the process-instance exclusion and add the listing regression, then return for review.

— reviewer, Dijkstra