---
id: 01MAD6TVXEBP503QXMJD9CVG45
item_id: 01MAD3PR8MYC347ZYRS4FVWVT0
created_at: 2026-12-21T21:06:39.196626353Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Added on the owner's decision (Wave 08 Cycle 06, decision 22, 2026-12-21): one more Windows failure seen once, which vh-qvz7e's close leaves here.

`manyhands::document_promotion` `quality2_f11_does_not_adopt_reclaimed_owner` failed alone on Windows in Build 50799273445 (a filtered run of vh-qvz7e's five tests, at `a5a92018`) after 166 s. Its observations: `2110 0 0`, `2110 1`, `2110 3`, `2110 7 0`, `2110 9 0`, `2110 10`, `2110 11`; no `2110 2`. The foreign refresh reached its persist hook (`2110 3`); the first, ordinary refresh never did, and the main thread waited the whole 120 s at `held.recv_timeout` (`tests/document_promotion/quality.rs`, about line 248). The persist hook runs before the refresh takes the repository's lease (`src/repository.rs`, about line 2186), so a parked foreign refresh holds no lease there; the likelier cause is that the ordinary refresh returned early, before its hook. Alone, unloaded and against a 120 s bound, it is not a speed problem. It passed in every run since: Build 50811305559 (alone, 36 s) and the whole Build run 50851769652 (15.9 s, first attempt); in Cycle 04 it failed the same way at 30 s and passed on retry.

Cycle 06 added observations of each refresh's result as it returns (`2110 12 <outcome> <kind>` for the ordinary refresh, `2110 13 …` for the foreign one; outcome 1 Refreshed, 2 IndexPending, 3 RetryRequired, 10 an error; kind 0, or `RepositoryErrorKind as u128 + 1`), so its next failure will show how the ordinary refresh returned.