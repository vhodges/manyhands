---
id: 01MA4S9SHQ0X19XM14FX2YY9JW
item_id: 01M6RAA5FF2FN3M52QS8TW409W
created_at: 2026-12-18T14:36:12.09935047Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 7 (the GitHub evidence runs, K-4, K-6), 2026-12-18, on `775733e8`. Details in the ledger, commit `f8dc61eb`.

Regression, Linux x86_64 (https://github.com/vhodges/manyhands/actions/runs/50295744610): 108.7 min in all (build 7 min 51 s, nextest 98.4 min): 9,007 passed, 3 failed; doctests and the desktop lint passed. Build (regression, all) (https://github.com/vhodges/manyhands/actions/runs/50295750329): Linux x86_64 108.3 min (Cycle 02's cargo test: 274.8 min), 9,006 passed, 4 failed. The owner had the run cancelled at 14:33Z: Linux aarch64 was then 89% through after 111 min of tests (Cycle 02's timed out at 345 min), macOS 49% after 91 min (after a 31-minute build; Cycle 02: 296 min), Windows 19% after 101 min.

vh-648rh is fixed: Windows compiled every test target for the first time and ran 1,749 tests (237 failed: its lib tests have never run there before).

Decision 5's Windows gate is not met. Windows' lib tests took 13.3 s each on average (median 3.6 s) against 1.98 s (0.43 s) on Linux, while its fastest tenth took 0.012 s, so the time is the tests' own work, not nextest's process start-up; the whole suite would run far past 345 minutes on a 4-vCPU runner. Per the plan, this stops for the owner.

Failures, classified: the real-sandbox factory tests the_design_checkpoint and launch_hands_bubblewrap_its_descriptors failed the same way under cargo test in Cycle 02's run (old-suite; aarch64 adds two more of that class); macOS's 13 so far all failed in Cycle 02's run too. New under nextest: desktop confirm_tests::enter_confirms_esc_cancels_and_focus_returns failed in both Linux x86_64 runs (focus asserted straight after Escape while the close is in flight); cli authoring_exits::no_c3_verb_echoes_a_sentinel failed once, a latent random failure (its sentinel 'qx' can occur in a random temporary-directory name in the printed path). No ticket names any of them yet.