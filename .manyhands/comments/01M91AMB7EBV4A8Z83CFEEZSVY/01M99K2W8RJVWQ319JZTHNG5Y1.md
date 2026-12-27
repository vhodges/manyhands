---
id: 01M99K2W8RJVWQ319JZTHNG5Y1
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-08T01:08:24.668898619Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 06 (vh-eqzn3), approved by the owner on 2026-12-07 (decision 14) with implementation authorized; names are as planned in docs/Cycles/wave-07-cycle-06-dispatcher-foundations.md. Cycle 07 depends on Cycle 06b (vh-ydygm), which depends on Cycle 06.

An obligation on this Cycle: the sandbox neither mounts the factory directory nor sets `MANYHANDS_FACTORY_DIR`, so that a worker's `agent` or `queue` write finds no store to approve in (Cycle 04's obligation that agents never approve definitions by writing them).

`factory.toml` refuses every key Cycle 06 does not read (its K-2): this Cycle adds its own keys (the skill and plugin sources, the sandbox's extra paths, the harness settings) with the code that reads them. Workers are named in `factory.toml`, a list per agent (decision 4): letters, digits, spaces, `.`, `-` and `_`, unique ignoring case, never `Manyhands Factory`, not ending in a space or `.`; a name is also its folder under `workers/` and its `--worker` argument, so `factory follow --worker` takes it as written.