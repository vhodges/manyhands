---
id: 01MA8PBB0JRVC1P77CEPWR40RW
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-20T03:01:34.991640918Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Build runs at `e70dc434` (owner-approved): `suite=ci` 50566524782 passed on both Linux targets and on macOS (macOS lints clean); Windows' Lint failed on one test helper used only by Unix tests (`dispatcher_tests.rs`'s `lines`). Filtered Windows run 50566527138, 17 tests: the four entry-limit tests pass under the 60-minute limit (1,401 to 1,521 s), the two halves of the split retirement case pass, and the `cli` text golden passes.

The key-store diagnostic (R-8) found the cause of the nine CLI key-verb failures: on Windows `directories::BaseDirs::new()` needs the profile and both AppData known folders, and under the CLI tests (`USERPROFILE` a temporary folder without `AppData\Roaming`) it returns none, so `KeyStore::for_current_user` answers `HomeUnavailable` and the verbs `internal_error`.

Owner decision in chat, 2026-12-19: (22) the fix is in the product: the key store and the CLI's three other home lookups take the home as `std::env::home_dir()` does on Windows (`USERPROFILE`, then the profile API), with Linux and macOS unchanged; no AppData needed; keys stay in `<home>\.ssh\manyhands`; no CLI answer changes. Task 7d, with Task 9's last Windows lint, is with an implementer.