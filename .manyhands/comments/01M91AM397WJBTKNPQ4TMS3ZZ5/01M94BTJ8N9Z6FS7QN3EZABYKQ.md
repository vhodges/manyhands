---
id: 01M94BTJ8N9Z6FS7QN3EZABYKQ
item_id: 01M91AM397WJBTKNPQ4TMS3ZZ5
created_at: 2026-12-06T00:24:58.313835977Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 02, vh-s86v0 (`01M91AKXWABH7V40A19JQ0ZV8E`), whose Cycle document, design and plan the owner approved on 2026-12-05 (Cycle document `01M94602PC8W2RY0SFA7R86HK8`, decision 7). Implementation has started; nothing has landed yet.

Queues from definitions in the desktop's queue suggestions, as the two sessions agreed: whichever of Cycles 02 and 04 finds the other merged, at any of its checks, does the wiring. The last check is immediately before its own `ticket close`, after review approval and after telling the other session, which holds its own pre-close check until that close is done. Found there, the wiring is its own reviewed task with its changed tests and the owner's approval again.

The wiring: a background read of `RepositoryService::declared_queue_names` whose result the workspace keeps beside its loaded `Tickets`, and `suggestions.add(Field::Queue, Some(name))` for each name in `ItemPane::take_loaded_tickets` (`src/desktop/view/item/sheet/fields.rs`), where Cycle 02 adds `Field::Queue` and the queue suggestion set (`src/desktop/model/edit/fields.rs`). Cycle 02 edits nothing under `src/desktop/model/activity/`, so `ACTION_WORDS` is this Cycle's alone.