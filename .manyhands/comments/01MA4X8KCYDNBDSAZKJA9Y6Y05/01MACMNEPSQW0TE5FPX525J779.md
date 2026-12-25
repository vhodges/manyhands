---
id: 01MACMNEPSQW0TE5FPX525J779
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T15:49:07.372581189Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Trial and Task 8 (2026-12-21). The trial, Build 50811625423, on all four platforms: Windows' tests with the temporary directory on D: took 320 s against 734 s on C: (56% shorter), so D: is kept; twice the threads helped nowhere conclusively (Windows none; Linux about 10% but a factory test failed; macOS inconclusive, its second trial running as Build 50833087910); debug information as line tables builds 16% (Windows) to 31% (macOS) faster, kept everywhere; `rust-lld` no faster, not kept. 8.3 names on D: made the 100,001-entry test 20 times slower (368 s against 18 s), so by owner decision 19 the D: step makes the short-named directory and turns 8.3 names off again; the start-first priority is then not needed (ruling R-E6).

Task 8 done (`985c5b30`, `0ad0333b`): Build builds the test targets in their own step, moves Windows' temporary directory to D: through the short alias, writes the line-tables setting, and splits every platform with `slice:` partitions (Windows 6, macOS 4, each Linux 5; 20 jobs); the trial mode is removed. The review caught that nextest refuses `--no-fail-fast` with `--no-run` (fixed). Checks: actionlint, the PowerShell parse check, the matrix script and the build step's argument parsing. Next: the smoke run on all platforms (decision 14).