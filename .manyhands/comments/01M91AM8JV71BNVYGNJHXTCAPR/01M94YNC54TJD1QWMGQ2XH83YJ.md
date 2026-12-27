---
id: 01M94YNC54TJD1QWMGQ2XH83YJ
item_id: 01M91AM8JV71BNVYGNJHXTCAPR
created_at: 2026-12-06T05:54:33.900167795Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 04, vh-r0fxr (01M91AM397WJBTKNPQ4TMS3ZZ5), whose Cycle document, design and plan the owner approved on 2026-12-05. Implementation is starting and nothing has landed yet; names are as planned, and that branch's execution ledger records any change. Design Part G lists the library surface this Cycle builds on.

Left to this Cycle by Cycle 04's decisions: evaluating each agent's take alternatives (manyhands::factory::TakeAlternative: a TicketFilter with readiness Ready and closure Open, which includes closing tickets, plus person_commented_since and changed_since); TicketFilter::matches is pub(super), so a public wrapper is needed; excluding tickets in no queue, closed or closing; and pausing agents, and telling the operator, for a registration whose governance is conflict, unreadable or not complete (decision 9: one unreadable registration marks every other incomplete), whose set or agent is invalid, or whose definition files wait for approval.

Governance: call governance(sets, Some(&approved_coverage(store))) over definition_sets(DefinitionTip::Published) from the factory's data directory. With approvals read, coverage only grows without approval (decision 13): a hub keeps its approved serves when its workflow or whole factory directory is deleted, does not parse, or drops a repository; and a hub that turns pull-request keeps its approved coverage until it is back in direct mode or the operator unregisters it, which Cycle 06 should explain in its notice (decision 15, a departure from the RFC's 'serves none').

The store: Cycle 04 creates store.sqlite3 inside an existing factory directory (never the directory itself; factory setup does that), with store_migrations(name) and definition_approvals(source, path, digest, content, approved_at, approved_by, removed). Cycle 06 adds its tables as further named migrations. The directory is MANYHANDS_FACTORY_DIR, read by the CLI only, or BaseDirs::data_local_dir()/manyhands-factory; the library takes it through RepositoryService::with_factory_directory. One approved version per source URL and path (decision 1); a write approves only over an approved or absent base (decision 2).