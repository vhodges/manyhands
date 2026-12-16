---
wave: '03'
id: 01M4EHGE7YFBPRHY20X178572K
title: 'Version the index: schema and content'
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
The registry (`manyhands.sqlite3` in the data directory, which also holds the index) records no version of its own. Two needs, to be designed together:

- **Schema version.** `migrate_registry` (`src/repository/discovery.rs`) probes for each table and column in turn (`sqlite_master`, `pragma_table_info`) and adds what is missing, through more than a dozen migration functions and a few inline checks; `ITEM_READ_COLUMNS` alone lists nine columns. The only version it reads is SQLite's own `PRAGMA schema_version`, which `RegistryMemo` uses to skip migrating a file it has already migrated, not to tell which build wrote it. A stored version would replace the probes and let a build refuse, or rebuild, a registry newer than it understands.
- **Content version.** An older build sharing the data directory can refresh an index that a newer build migrated. It rewrites item rows without the columns it does not know and leaves the index reading `current`. A version on what each refresh wrote would let the newer build see that and report `stale`.

## Since this was filed

On 2026-10-08 no builds were in use, so this was not urgent. Since then 0.2.2 and 0.3.0 have been published and are on the Homebrew tap, the owner uses Manyhands at work, and this project's factory runs a pinned build.

- 0.3.0 added `queue`, `priority`, `assignee`, `worker` and `worker_since` to `discovered_items`, and `publication` to `repositories`. 0.2.2 knows none of them, and still opens a data directory that 0.3.0 has used (checked at the 0.3.0 release, 2026-12-16). Expected from the code, not run: a 0.2.2 refresh writes ticket rows with those columns empty, and 0.3.0 then reads them, with the index `current`, so its lists, queues and ready order lose the tickets' fields until it next refreshes that context.
- On 2026-11-09 builds from unmerged ticket branches ran migrations that later changed before they reached main, and the owner's registry no longer matched any build. A stored version would have shown the mismatch when the registry was opened.
- A rule stands in for the check today: AGENTS.md says not to run the Devenv-pinned `manyhands-cli` on this machine's registry, only a build of current main.
- The registry is more than the index now. It also holds operation records, request journals, host trust pins and key records, so rebuilding on a mismatch can apply only to the index tables.
- A precedent: the factory's store (`store.sqlite3`, `src/factory/store.rs`) records its named migrations in a `store_migrations` table.

Found during Wave 03 F1 (`01M4CC0VMQ7R15A7M9SPN3KB67`). The F1 execution ledger, `docs/plans/2026-10-07-wave-03-foundation-01-read-boundary-and-results-execution.md`, holds the original detail. Text refreshed 2026-12-16 against main `6c098e82`.

## To decide in planning

- One version for the whole registry, or one per area, as the factory store's named migrations are.
- What an older build does with a newer registry. Today an additive change is harmless to reads (0.2.2 opens a 0.3.0 registry), and that is worth keeping, so the check may need a lowest-build-that-can-read version alongside the version written, rather than strict equality.
- Whether the content version is kept per registration or per context.
- How a registry with no version, as every one is today, is adopted.

## Acceptance Criteria

- The registry records the schema version it was created or migrated to, and the version of the build that last refreshed each registration.
- A build opening a registry with a newer schema neither corrupts it nor reports it `current`, and says which build it needs.
- A registration last refreshed by a build that wrote less is reported `stale` until refreshed.
- The index stays disposable: deleting its tables and rebuilding gives the same result, and nothing else in the registry is lost.
