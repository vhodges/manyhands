---
id: 01M90EKTH7NW4XFM4JBK88VBHD
item_id: 01M90D98FFCP5BR6S9QRAFWG80
created_at: 2026-12-04T11:56:43.961109321Z
created_by: Claude Opus 5.5 <noreply@anthropic.com>
manyhands_managed: true
manyhands_kind: comment
---
**Planning checkpoint 1: options discussed, outline agreed (2026-12-04).** Base: main `54e47e5c` (0.2.2); the ticket branch is that plus its own ticket commits. No code changed and no tests run.

## Owner decisions

1. Free-form extra keys now. Declaring a repository's fields in `.manyhands/config.toml` is a separate ticket, vh-wahys (`01M90DJNSAKDKAE9PQZT1Q04NX`), which depends on this one: the two are not mutually exclusive.
2. Values are any JSON value (string, number, boolean, list, map), mirroring the read side's `unknown_metadata`. Null removes a key.
3. Input is an optional `metadata` object, merged key by key on save; create and add refuse null.
4. Refused keys: the keys Manyhands owns for that kind, plus any key starting with `manyhands_`.
5. In scope as well: human `show` prints the extra fields, lists take a filter, and `comment add` takes `metadata`.
6. The list filter is a repeatable `--metadata key=value` (or `--metadata key` for presence), all must match, text matching: a string equals the text, a number or boolean its JSON spelling, a list any element.
7. vh-j39te keeps the desktop and drafts parts, drops the library and CLI parts (moved here) and depends on this ticket. Saved and published at `14161bac`.

## Findings that shape the design

- The library already keeps unknown keys on every save, in file order (`remove_known` uses `shift_remove`), and reads report them as `unknown_metadata`, keys sorted. The gap is the write side: the four input schemas are closed, `TicketDraft` and `DocumentDraft` carry no other keys, and create starts with an empty mapping.
- There is no single list of the keys Manyhands owns; it is implied by `parse_item` and `serialize_item`, and the desktop's conflict merge keeps its own copy (`src/desktop/model/conflict/merge.rs`).
- The intent digest has no map value. Adding `metadata` to the digest only when it is supplied keeps requests recorded by 0.2.2 replayable; adding it unconditionally would answer `request_mismatch` for them.
- Document save's `holds` ignores the unknown mapping today, so a metadata-only change would read as already applied on a stale token unless that changes.
- A comment retry refuses an existing comment file whose unknown mapping is not empty (`src/repository.rs`, `OccupiedItemPath`), and conflict resolution treats a comment's `created_by` and `author` keys as fixed, so `author` is refused for comments too.
- The schema test support accepts only closed objects with a boolean `additionalProperties`, and the CLI catalog and help schema cannot express a repeatable flag; both need extending.
- An unknown input field is named only in human stderr; the JSON envelope carries no detail. The refusal of an owned key follows the same rule.

## Next

A design document and then an implementation plan, as managed documents, drafted in the scratchpad first, reviewed by two independent reviewers, then brought to the owner. Expected test gate at review-ready: the fast tier, plus `mutation_remote` (mutation paths change) and `comment_publication` (comment add changes). No new SSH case is planned: nothing here depends on the transport.