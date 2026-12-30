---
id: 01M9TMDNF2YS9MTFB81DYCAPBJ
item_id: 01M90SYXMY51VRHZSPFWC1Z3Z6
created_at: 2026-12-14T15:58:26.516357142Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: 2b89739e.

Plan: (1) add row 6 to choosing_a_private_key_fills_its_public_key_file: page fill, then typed public path, then private Browse… keeps the typed path (item 1). (2) item 3, per the owner's decision: submit_import also resets browse_not_text, public_filled and public_check; test in keys_tests (not-text note cleared, public_filled cleared, pending look-up dropped); amend the design's "until the next Browse…" wording. (3) item 4: assert one Tab from key-import-public lands on key-import-public-browse, same for private, in sharing_and_keys_by_keyboard. (4) item 5: browse_note and key-import-location use text_xs as IMPORT_NOTE does, no test. (5) item 6: module doc of keys_tests.rs mentions browse. (6) item 2: try to stage a held look-up deterministically; else record as not worth doing.

Proof: item 1 by the new row (and a mutated check fails it); item 3 by a new test; item 4 by the keyboard test; items 5 and 6 need no test.