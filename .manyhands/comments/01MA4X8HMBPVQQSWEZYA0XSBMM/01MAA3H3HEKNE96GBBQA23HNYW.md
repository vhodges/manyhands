---
id: 01MAA3H3HEKNE96GBBQA23HNYW
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T16:11:10.191745581Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 2 done (2026-12-20, `586cc2c3`): `scripts/test-times.py` (`report`, `baseline`) and its baseline `.config/test-times.json` (the reference run 50615081947's Linux JUnit: 9,030 tests, 22,891 test-seconds, budget 1.25, slowest speed 1.8, a speed sample of 241 tests); the Regression workflow's "Test times" step (`continue-on-error`) and its job timeout 240 minutes; AGENTS.md's "Test times" and "The baseline" bullets. `scripts/slowest-tests.py` stays. Unit tests: 37 OK on Python 3.14 and 3.12. The reference Linux file reports speed 1.00 and no warning. Task review: approved, six Minor findings parked for the final fix wave.

The warning's check (K-10): `02f42b62` sets the budget to 0.5; a Regression dispatch of this branch follows (approved in advance, decision 9), then a commit setting it back to 1.25.