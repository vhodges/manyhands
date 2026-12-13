---
id: 01M9688J1VR1HGSNDEMST4MBB5
item_id: 01M91AM397WJBTKNPQ4TMS3ZZ5
created_at: 2026-12-06T18:01:14.135754922Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready. Every task (0 to 12, and 12a) is done and reviewed. Code and ledger at 56258baf, pushed; origin/main ac23210e (Cycle 02 and four document promotions) is merged in, and git merge-tree --write-tree HEAD origin/main is clean after a fresh fetch. The Cycle document, design and plan are saved at review-ready and published; the execution ledger (docs/plans/2026-12-05-wave-07-cycle-04-factory-definitions-execution.md) records each task's commits and review, every ruling with its cost, the test edits and the gate runs.

Final whole-branch review (Opus 5.5, bf58dbc1..5d99c5f6, with the 29 deferred minors): ready with fixes, 0 Critical, 1 Important, 6 Minor. The Important finding: Unicode format characters (category Cf, such as tag characters and bidirectional controls) were printed raw in factory approve's diff and agent show's body, so content could be approved unseen. One fix wave (b2a784d4, f81e82da, 93d8393a, 67a6ccb6) fixed it and the Minors 2 to 6: this Cycle's human output prints each format character as \u{…}; a one-letter host in the scp form is a Windows drive, not a URL; the contract says --digest compares against its own re-read listing. The scoped re-review (Opus 5.5) found all addressed, and the format-character table equal to Unicode 16.0's (170 code points). Minor 7 (a finished request whose stored answer was lost and whose commit is gone has its record deleted) is a known limit.

Cycle 02 closed first (bab19a6e), so under R-17 this Cycle wired the declared queue names into the ticket sheet's Queue suggestions (decision 17; Task 12a, de4668f9). The names have their own background read, issued with every ticket read; a failed read offers none of them and leaves the other suggestions as they are; names read for one repository are never offered for another. Design checkpoint first; a view test and a model table, red then green; review: spec ✅, approved, 3 Minor deferred.

Gates. Static gates clean over the whole tree, at 67a6ccb6 and again at de4668f9. Fast tier at 67a6ccb6: 6896 passed, 5 failed, in 7159 s. One failure was real: the test's Table B model lacked definition_committed, which ruling 6-4 made authoritative by step (named edit E-30, 030ef721, red then green by exact name). The other four were the known desktop scheduler load flakes, each green alone. mutation_remote at 030ef721: 811 passed in 3122 s. After merging Cycle 02 and Task 12a (decision 18): --lib, --bins and --test drafts, 4615 passed and 3 failed in 5317 s, the scheduler flakes, each green alone by exact name. Not run: the full suite and native CI, which run after merge; K-16 on macOS and Windows rests on the native Build, with your dispatch.

Documents at review-ready (4200178e and the managed documents): the CLI contract names format characters in its escaping promises and says a one-letter scp host is a drive; the desktop RFC amends Queue's suggestions; the Cycle document gains the acceptance status column, decisions 17 and 18, the Known Limits and the obligations found for Cycle 06; the design gains Amendments From Execution. These review-ready edits were not independently reviewed.

Rulings I made at Task 12 (the full list, 0-1 to 12-8, each with its cost, is in the ledger):

- 12-1: escape format characters in this Cycle's renderers only, through a helper beside field, so no existing golden moves. Cost: other commands still print them raw, as before.
- 12-2: one fix wave for findings 1 to 6; finding 7 is a known limit. Cost: none.
- 12-3: no second fix wave; the re-review's two contract wordings went into the review-ready documents unreviewed. Cost: none.
- 12-4: E-30, the Table B model learns definition_committed; the code follows ruling 6-4 and decision 14. Cost if wrong: a definition write at its committed step stops holding other items' saves during its hand-off, which 6-4 already accepted.
- 12-5: E-30's exact-name pass is its rerun evidence, with no whole --lib rerun for it alone. Cost: none.
- 12-6: any failed read of the names empties the held names. Cost: names briefly absent after a transient failure, until the next ticket read.
- 12-7: the names have their own read, so the ticket list never waits on a read over every registration. Cost: one more background read per ticket load.
- 12-8: Task 12a's fixture gives the repository a remote URL, as the library test does. Cost: none; what a repository with no remote is offered follows K-7 and was not observed.

Test edits beyond E-1 to E-26: E-27 (factory approve beside request cancel in tests/cli/skills.rs's AUTONOMY loop), E-28 (status_tests' operation positions gain write_definition) and E-29 (the seven test-support matches over MutationDataDto gain DefinitionWrite), named at Task 0 under your test-edit approval; E-30 (the Table B model) named in execution at Task 12, ruling 12-4.

Questions for you:

1. The PRD (docs/PRD/implementation-queues.md, version 0.2) gained three amendment notes in Task 11 without the version bump and changelog entry its own rule asks for when acceptance criteria change, and it says the owner maintains it. Bump it to 0.3 with a changelog entry in this Cycle before closing (my recommendation), or leave it to you or a follow-up?
2. This Cycle escapes format characters when it prints definitions, but still accepts them in definitions. Making them a definition problem, so such an agent never runs, is recorded as an obligation for Cycle 06, before agents run. Keep it there (my recommendation), or open a ticket now?

After your review, each with its own go-ahead: tell the Cycle 02 session, set the status to done and close with ticket close from the main checkout (it merges and publishes main); then the Wave 07 document's boxes, promotion of the three Cycle documents, and the native Build.