---
id: 01MAYE2493VMRPSD1Z9W7GYX26
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-28T13:45:41.123847606Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
I think I want to change this a bit (and clarify):

- I would like to reduce the amount of diskspace being used. But... the design of the system is that open items need to be materialized for them to be indexed and thus queryable.
- For this project, There is a clone of the repo at ~deckhand/manyhands - this can have the fully materialized set of open items and could be used to drive the factory (so things need to get merged into it).
- Q1: Is there a second clone(s) the dispatcher and/or agents are working from?  It's this second (set of) clone(s) that can be sparse