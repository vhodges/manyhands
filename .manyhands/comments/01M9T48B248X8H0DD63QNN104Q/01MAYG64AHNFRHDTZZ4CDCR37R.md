---
id: 01MAYG64AHNFRHDTZZ4CDCR37R
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-28T14:21:58.401468729Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
q2: I do not work in that clone - it exists soley as the launching place for the factory (eg it's reading the config there), it has no other purposed.  To answer the question (and reduce the ambiguity - albeit at less isolation).  The factory should probably reuse the same clone that it started from as it's own working copy - agents still get their isolated sparse clones.

q3: Moot if we don't have an extra clone for the factory

q4: Nothing is keeping clone in ~deckhand upto date (manyhands is not running against it and nothing is polling or git fetching for it).  I might argue that by re-usuing it address this as well.

Thoughts?