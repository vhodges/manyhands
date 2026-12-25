---
id: 01MAD6CA9MP7CBPYREGFKPH7A7
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T20:58:47.074548618Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready (2026-12-21). Branch `manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`, main `b4bf18d5` merged, `git merge-tree` clean. The execution ledger, `docs/plans/2026-12-20-wave-08-cycle-06-faster-build-runs-execution.md`, holds every run, verdict and ruling.

K-1, the trial: Build 50811625423 (all four platforms) and 50833087910 (macOS again). Kept: Windows' temporary directory on D: (its tests 56% shorter), debug information as line tables on every platform (builds 16 to 31% faster). Not kept: more test threads (no conclusive gain anywhere; a factory test failed with 8 on Linux), `rust-lld` (no gain), the entry-limit priority (ruling R-E6: with 8.3 generation off they take 18 to 130 s).

K-2 to K-5, Build (`985c5b30`, `0ad0333b`): the test targets build in their own step; Windows' regression jobs put TMP and TEMP on D: as `D:\a\_temp\MANYHA~1` with 8.3 generation turned off again (owner decision 19); `CARGO_PROFILE_DEV_DEBUG=line-tables-only`; `slice:` partitions, Windows 6, macOS 4, each Linux 5.

K-8, timeouts (`50deee1b`): Windows 115, macOS 120, Linux x86_64 95, aarch64 75 (twice the slowest job of the final runs); a filtered run 345.

K-11, the final runs at `31a16ebc` (decisions 15, 20, 21): set run Build 50851764064, whole run 50851769652, `suite=ci` 50851776237. Longest job, set run: Windows 38.4 minutes (was 62.9), macOS 40.7 (48.5), Linux x86_64 47.2 (141.5), aarch64 35.9 (136.6); whole run: 56.5 (90.7), 59.5 (67.4), 47.4 (109.4), 37.3 (142.7). Every job of the whole run and `suite=ci` green after one rerun of the failed and never-started jobs (decision 20); the set run's Windows jobs 4/6 and 6/6 stayed red on a receive-update race in two SSH test files, fixed by the fixture's barrier (decision 21, `894f3050`) and checked by Build 50891980408 (Windows, both targets whole, green). The flakes seen once and the same race elsewhere are vh-j01tj and vh-qzrw7. Build 50891985137 (all platforms, filtered) checks the timeouts commit: green.

K-7, vh-qvz7e: hang bounds and observations (`d1126641`, `568fcc04`), the harness prints a failed case's location and, in privacy targets, its message (`3424e78f`), the retry entry removed; all five passed first time on Windows in the whole run. K-9: the coverage tools read partitioned Linux runs (`68f4f6d4`). K-10: AGENTS.md (`081ad12c`, `6ca766a3`, `e2145d3e`).

Tests at review-ready: the static gates, the local CI tier, every SSH-harness target whole, `cli`, `mutation_contract`, `read_contract`, the scripts' unit tests and the nextest checks, in one systemd unit, all green; after decision 21's barrier, `remote_synchronization` and `document_promotion` whole again, green. CI green at `594ed058`.

Settled: U-1 (D: makes 8.3 names on `fsutil 8dot3name set D: 0`), U-2 (`rust-lld` links, no faster), U-3 (the tests compute: twice the threads doubles each test's time), U-4 (two builds fit), U-5 (the test step rebuilds nothing); U-6 moot (decision 10). Named edits: E-1 to E-8, E-9 (the diagnosis observations, decisions 12 and 17), E-10 (the barrier, decision 21). Decision 3's fallback was not needed.

Open for the owner: `quality2_f11_does_not_adopt_reclaimed_owner` failed once alone on Windows (Build 50799273445: its first refresh never reached its persist hook in 120 s) and has passed every time since; its cause is not found. Then the close sequence.