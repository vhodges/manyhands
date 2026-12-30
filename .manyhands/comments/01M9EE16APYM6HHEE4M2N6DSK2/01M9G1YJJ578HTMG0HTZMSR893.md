---
id: 01M9G1YJJ578HTMG0HTZMSR893
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-10T13:23:19.427712276Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 07 (vh-pwd36), whose documents the owner approved on 2026-12-10 (its decision 21), with implementation authorized (its decision 22): docs/Cycles/wave-07-cycle-07-workers-sandbox.md (`01M9EHCY4KG9R1P69EP608BCEQ`) and its design (`01M9EHD0FNDB2AXT0BD8F6Q0FY`) and plan (`01M9EHD2VX67PFGVA2A87QH0HM`). Nothing has landed yet; names are as planned.

Its obligations on this Cycle:

1. **The harness home** is `workers/<worker>/home`, emptied before each run, and `HOME` names it. The credential file is mounted in the `Harness` sandbox shape and in whatever shape `factory login` runs in, through the sandbox builder's mount list (design Part B).
2. **Built-in harnesses** are `HarnessSpec`s the host knows beside `factory.toml`'s `[harness.<name>]` tables (decision 12: `command` with `{prompt}` and `{worktree}`, optional `model_args` with `{model}`). Whether a custom harness may take a built-in's name is this Cycle's to decide. The pause `harness_unavailable` reads the set of runnable harnesses, which gains the built-in ones.
3. **`factory check`** gains this Cycle's harness, login, definition and key checks after Cycle 07's sandbox checks, in the same `factory_check` data.
4. **`factory follow`** reads `logs/run-<run>.log`, which Cycle 07 already writes free of terminal escape sequences and cuts at 64 MiB.
5. **The Nix daemon** is mounted only when `factory.toml` says `nix_daemon = true` and the daemon reports the operator untrusted (Cycle 07's decisions 10 and 17); a harness that needs Nix builds needs both, and its builds reach the host's network.

Also from Cycle 07: no stage inherits the dispatcher's terminal (standard input `/dev/null`), and a seccomp program refuses the kernel keyring calls in every sandbox (its decision 18); a harness's login and rate-limit handling should not rely on either.