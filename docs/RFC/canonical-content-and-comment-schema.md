---
title: "Canonical Content and Comment Schema RFC"
date: 2026-09-30
status: approved
author: "Vince Hodges <vhodges@gmail.com> && OpenCode"
manyhands_managed: true
manyhands_kind: document
id: "01K6YQ1Z2V6B8N4M3R5T7W9X0A"
---

# Canonical Content and Comment Schema RFC

## Summary

This RFC defines the version 1 canonical representation for enabled-repository
configuration, managed documents, tickets, and comments. Markdown and tracked
repository configuration are canonical; the local SQLite index defined by the
repository/index RFC is only a rebuildable cache.

This RFC implements the representation decisions assigned to it by the approved
[MVP architecture RFC](mvp-rfc.md). It is a Wave 1 prerequisite for local
content, context identity, checkpointing, and discovery work.

## Scope

This RFC specifies:

- The tracked enabled-repository marker and configuration.
- Paths and stable identities for documents, tickets, and comments.
- Required Markdown front matter and validation behavior.
- Comment threading and deterministic ordering.
- Explicit migration of existing marker-only documents.

It does not specify Git branch operations, SQLite tables, SSH credentials,
desktop interaction, or CLI grammar.

## Normative Terms

The terms **MUST**, **MUST NOT**, **SHOULD**, and **MAY** are normative. A
conforming implementation MUST preserve unknown front-matter keys and
user-authored Markdown body content during a read-modify-write operation.

The [desktop/editor RFC](desktop-information-architecture-and-editor.md),
approved on 2026-10-05, applies that preservation contract to rich-text and
source modes. Viewing, switching modes and no-change saves preserve original
source. Rich-text editing retains unsupported constructs and untouched source;
it does not silently reserialize or simplify an entire document. Actual metadata
edits preserve unknown values even when YAML formatting changes. As amended on
2026-10-07 and by Wave 03 D3 on 2026-10-26, a desktop save after an actual
edit may also write the selected editor's recorded load normalization of the
body (desktop RFC); the desktop/editor RFC bounds that exception. It does not apply to the CLI or the
headless library.

Browsing and repair MUST NOT silently change identity. Adoption of marker-only
content explicitly previews any generated ID; existing valid IDs remain stable.
Repair cannot bypass uniqueness, closure fields or the no-reopening boundary.
These interface rules introduce no canonical schema or ID migration.

## Repository Configuration

An enabled repository MUST contain this tracked file:

```text
.manyhands/config.toml
```

The containing `.manyhands` directory is the repository marker. Its tracked
contents are canonical. The local worktree directory described by the Git RFC
is not canonical and is excluded separately.

Version 1 configuration has this shape:

```toml
format_version = 1
primary_branch = "main"
publication_remote = "origin"
```

`format_version` and `primary_branch` are required. `publication_remote` is
optional and is omitted for a local-only repository. `primary_branch` and
`publication_remote` are nonempty Git reference and remote names respectively.
Unknown configuration keys MUST be retained when rewriting the file so future
versions can add settings safely.

The optional keys `ticket_slug_prefix` and `ticket_slug_code_length` are
defined by the [ticket relationships and short codes RFC](ticket-relationships-and-short-codes.md).
Both may be absent.

Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): the configuration also holds the repository's mode and, optionally, its forge. `integration` is `"direct"` or `"pull_request"`, spelled exactly, and a missing key means direct. Any other value, or a value that is not a string, makes the configuration invalid. `[forge]` is an optional table: `kind` is one of `bitbucket-cloud`, `bitbucket-data-center`, `github` or `gitlab`, `web_url` and `pull_request_url` are absolute `https://` or `http://` URLs, and `pull_request_url` contains `{source}` and may contain `{target}`. A `[forge]` table holds a `kind` or a `pull_request_url`, and its unknown keys are retained as everywhere else. Version 2 configuration has this shape:

```toml
format_version = 2
integration = "pull_request"
primary_branch = "main"
publication_remote = "origin"

[forge]
kind = "bitbucket-cloud"
```

`integration = "pull_request"` requires `format_version = 2` and a `publication_remote`: a version 1 file that asks for pull requests is invalid. The guarantee for older builds is this: every configuration this build accepts as a pull-request configuration is version 2, every writer writes pull-request mode as version 2, and builds before this one refuse version 2 (a pre-mode build treats `integration` as an unknown key, so a version 1 file with it would not protect them). The mode and the forge are validated when the file is read and again when it is written. The [Pull-Request Mode RFC](pull-request-mode.md) defines what the mode means.

An absent, malformed, unsupported-version, or invalid configuration is a
visible repository problem. It MUST NOT cause Markdown content to be omitted or
rewritten.

## Canonical Paths

Version 1 uses the following paths relative to repository root:

```text
.manyhands/config.toml
.manyhands/tickets/<ticket-ulid>/ticket.md
.manyhands/comments/<item-ulid>/<comment-ulid>.md
docs/**/*.md
```

`docs` is lower-case and is the only managed-document root in version 1.
Managed document filenames and subdirectories are user chosen. Moving a
document changes its path but MUST NOT change its ID. Tickets use a stable
directory because future attachments can be added without changing the ticket
path. Attachments are out of scope for Wave 1.

`.manyhands/worktrees/` is a local implementation directory, not canonical
content of the primary context. The primary-context scan MUST NOT recurse into
it. Active Manyhands worktrees MUST instead be enumerated and scanned
independently as editing contexts.

Amended 2026-12-05 by Wave 07 Cycle 04 (vh-r0fxr; the Cycle's design D-2): `.manyhands/factory/` holds tracked definition files, `workflow.toml` and `agents/<name>.md`, that are not items: discovery neither indexes nor validates them as items, so a committed definition file makes nothing nonconforming, and they have no ID, no `manyhands_kind` and no place in the primary-context scan's canonical paths above. An agent file is a Markdown file outside the canonical directories, and discovery would read it as an out-of-path managed document if its front matter declared `manyhands_managed`, so an agent file must not carry that key: the definitions reader refuses it as an unknown key (`unknown_key`) and the agent is invalid. The files are read from Git objects at a branch tip by the [Implementation Queues RFC](implementation-queues.md)'s reader, which validates them as definitions and not as items (regular blobs of mode `100644`, valid UTF-8, at most 256 KiB), and the CLI's `agent` and `queue` commands write them. No canonical path, schema or `format_version` changes, and no migration is needed.

## Identifiers

Every document, ticket, and comment uses a canonical ULID. The serialized form
MUST be the 26-character, uppercase Crockford Base32 representation. IDs are
globally unique across all item kinds in a repository.

The ID is a stable identity, not a display label. It MUST NOT change when an
item is renamed, moved, promoted, closed, or copied into an editing context.
New IDs are generated only when a user creates a new canonical item or comment.

## Markdown Front Matter

Canonical item and comment files use YAML front matter delimited by `---`.
Required fields are listed below; values not listed here are permitted and MUST
be preserved.

Amended 2026-12-04 by vh-4wqvr (front-matter metadata): a ticket create, ticket save, document create, document save and comment add may write front-matter keys that Manyhands does not define (a project's own `wave`, `component` or `tags`), and may remove them again. The keys Manyhands owns are refused: for every kind `id`, `manyhands_managed`, `manyhands_kind` and any key that starts with `manyhands_` (the prefix is reserved); for a document `title`; for a ticket `title`, `type`, `status`, `project`, `team`, `closed_at`, `closed_by`, `slug`, `parent` and `deps`; for a comment `item_id`, `parent_id`, `created_at`, `created_by` and `author`. A key MUST NOT be empty, hold a control character (Unicode category Cc) or hold `=`, so that every key Manyhands writes can be named by a list filter. A value is any JSON value, written as the matching YAML. The write is a patch applied key by key: a key sent is set, a key sent as `null` is removed, and a key left out keeps its value and its place in the file. A create or an add sets keys and removes none. A new key is placed after the item's existing project-defined keys, which serialization writes before Manyhands' own keys, and a replaced key keeps its place. Setting a key to the value it already holds leaves the stored value as it is. The keys of a nested map are written in byte order of their UTF-8 text, whatever order the caller sent them in. A caller sends only the keys it changes, and never sends back a whole `unknown_metadata` it read: a read reports a value that JSON cannot hold (a YAML tag, a number that is not finite) as `null`, and sending that `null` back would remove the key (the design's R-16).

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): for a ticket the owned keys above also include `queue`, `priority`, `assignee`, `worker` and `worker_since`, so a ticket's `metadata` patch that names one is refused with `invalid_input` and writes nothing, and none of the five appears in a ticket's `unknown_metadata`. For a document and a comment they stay project-defined keys. The [Tickets](#tickets) section below says what the five hold.

### Managed Documents

Managed documents live under `docs/` and require:

```yaml
---
manyhands_managed: true
manyhands_kind: document
id: "01K6YQ1Z2V6B8N4M3R5T7W9X0A"
title: "Document title"
---
```

`title` is a nonempty string. The Markdown body after the front matter is the
document's canonical body. A separate description field is not required.

### Tickets

Tickets live at `.manyhands/tickets/<id>/ticket.md` and require:

```yaml
---
manyhands_managed: true
manyhands_kind: ticket
id: "01K6YQ2A4D8F1H3J5K7M9N0P2Q"
title: "Example ticket"
type: "feature"
status: "open"
project: "manyhands"
team: "core"
---
```

`title`, `type`, and `status` are required nonempty strings. `project` and
`team` are optional nonempty strings. The Markdown body is the optional ticket
description. Type and status are free-form project values; version 1 does not
define a controlled vocabulary.

A closed ticket additionally has both fields below. Their absence means the
ticket is open, regardless of its free-form `status` value.

```yaml
closed_at: "2026-09-30T12:34:56Z"
closed_by: "Vince Hodges <vhodges@gmail.com>"
```

`closed_at` is an RFC 3339 UTC timestamp. `closed_by` is the confirmed Git
identity used for the closing checkpoint. The closure lifecycle owns changes to
these fields.

Amended 2026-11-25 by Wave 06 Cycle 03 (vh-gy8gz): closure immutability applies once the primary holds the closure (the [Pull-Request Mode RFC](pull-request-mode.md), decision 20). A closure that only the ticket's branch holds is provisional: the ticket reads `closing`, and its `closed_at` and `closed_by` stay frozen, but a withdraw commit may remove both fields from that branch, and a ticket save refuses any other change to them (`invalid_input`, in both modes). In a remote synchronization of a ticket's context, a resolution or an external integration must keep the closure that the stage's fetched primary holds, and otherwise may keep none, the local side's closure or the incoming side's closure, never one resurrected from the base alone; a clean merge result that lacks the fetched primary's closure is given it, and a head that lacks it is not published. A closed ticket on the primary stays immutable, and every other synchronization keeps the rule above.

A ticket may also carry the optional `deps`, `parent` and `slug` fields
defined by the [ticket relationships and short codes RFC](ticket-relationships-and-short-codes.md).
They never decide conformity, they do not replace the ULID as identity, and
that RFC owns their validation.

Amended 2026-12-04 by Wave 07 Cycle 01 (ticket fields): a ticket may also carry the optional keys `queue`, `priority`, `assignee`, `worker` and `worker_since`, read from the front-matter mapping, where they stay, as `slug`, `parent` and `deps` are. A key that is missing or `null` is absent and reports nothing. A value of the wrong type or form reads as absent and adds one problem to the ticket, which stays conforming and keeps its ID, title, other fields and relationships: the five never decide conformity. The problem names its code and holds no text from the file. The forms are:

| Key | Valid value | Otherwise |
| --- | --- | --- |
| `queue` | a non-empty string without control characters | `invalid_queue` |
| `priority` | a YAML integer from 0 to 2147483647; smaller is more urgent | `invalid_priority`: a quoted `"1"`, `01` (which YAML reads as a string), `1.0`, `true`, `-1` and `2147483648` are each invalid |
| `assignee` | an identity | `invalid_assignee` |
| `worker` and `worker_since` | both present: `worker` an identity, `worker_since` a UTC time in the form `closed_at` takes (an RFC 3339 string whose offset is UTC) | `invalid_worker`, once, when either is invalid or one is present without the other; both then read as absent |

An identity is `Name <address>`: a name, one space and an address in angle brackets. The name and the address are each non-empty and hold no `<`, `>`, control character, or leading or trailing whitespace; the address holds exactly one `@`; the whole is at most 256 bytes. These are the rules `comment add` applies to an author, except that the address must hold exactly one `@` and the identity is not tried as a Git signature. YAML reads `+1`, `0x1`, `0o1` and `0b1` as the integer 1 and `-0` as 0, so each is a valid priority; any save of the ticket rewrites it as `1` or `0`. A save that leaves a key out keeps its value as written, valid or not: nothing is corrected. The CLI contract says how a ticket create and save set and clear `queue`, `priority` and `assignee`; no input writes `worker` or `worker_since`.

### Comments

Comments live at `.manyhands/comments/<item-id>/<comment-id>.md` and require:

```yaml
---
manyhands_managed: true
manyhands_kind: comment
id: "01K6YQ3B6E9G2J4K6M8N0P2R4S"
item_id: "01K6YQ1Z2V6B8N4M3R5T7W9X0A"
created_at: "2026-09-30T12:35:00Z"
---
```

`item_id` identifies a document or ticket. Root comments omit `parent_id`.
Replies include `parent_id` with another comment ULID for the same `item_id`.
`created_at` is an RFC 3339 UTC timestamp set when the comment is created and
never rewritten. The Markdown body is the comment content.

A comment may also carry the optional field below, as amended on 2026-10-07:

```yaml
created_by: "Vince Hodges <vhodges@gmail.com>"
```

`created_by` is the confirmed Git identity that created the comment, in the
same form as a ticket's `closed_by`. It is set when the comment is created and
never rewritten. It is optional: a comment without it is conforming, and its
author is reported as unknown. Manyhands does not derive an author from Git
history.

Amended 2026-10-30 by C4 (Wave 03 C4 decision 9): `created_by` comes from
the caller's validated input when the caller gives one, else from the Git
identity as above. `comment add` takes an optional `created_by` of the form
`Name <email>`, at most 256 bytes. The name and the email are each
non-empty, hold no `<` or `>` and no control character, and have no leading
or trailing white space; the email holds an `@`; and a Git signature made
from them gives both back unchanged. It is written verbatim, once, at
creation, and never rewritten. A commit identity is still needed for the
comment's checkpoint. A supplied value is not authenticated: any caller can
claim any author, as a hand-written file already can. Agents pass their
noreply identity; people omit it.

Comments form a tree of arbitrary depth. Root comments sort by `created_at`,
then `id`; direct replies use the same ordering beneath their parent. A missing
parent, cross-item parent, cyclic parent relationship, duplicate ID, or invalid
timestamp is nonconforming.

## Validation and Recovery

Validation is non-destructive. The scanner MUST report these conditions as
visible problems rather than hide or repair files:

- Content outside an allowed canonical path.
- Missing, malformed, or unsupported front matter.
- A required field with the wrong type, an empty value, or an invalid ULID.
- A kind/path mismatch, such as a ticket outside its ticket directory.
- Duplicate item IDs inside one scanned context.
- Comments whose item or parent cannot be resolved in that context.

Existing files that contain only `manyhands_managed: true` are discovered as
nonconforming documents. A repair workflow MAY suggest a title or generate a
ULID, but it MUST write the new metadata only after an explicit user edit and
normal checkpoint lifecycle. Indexing and refresh MUST NOT silently upgrade
them.

## Migration and Compatibility

Amended 2026-11-24 by Wave 06 Cycle 01 (vh-c2dtj): this is the compatibility decision for `format_version = 2` that the next paragraph asks for (Wave 06 Cycle 01's decision 8, and decision 21 of the Pull-Request Mode RFC). Versions 1 and 2 are supported, and any other version is invalid ("unsupported format_version; expected 1 or 2"). Only pull-request mode is written as version 2, so that a build without the mode, whose parser refuses every version but 1, refuses the repository instead of acting on it in direct mode. A version 2 file in direct mode, one without `integration` or with `integration = "direct"`, is accepted and rewritten as version 1. A direct-mode file without `[forge]` is written byte for byte as before. No canonical content is migrated: the change is to the configuration file alone, and no existing file is rewritten until something rewrites the configuration. This departs from the Pull-Request Mode RFC's note that it amends this RFC ("closure immutability only"): decision 21 cannot be delivered without this amendment (Wave 06 Cycle 01's design, R-13).

`format_version = 1` is the only version supported by this RFC's original text. Later schema
versions MUST provide an explicit compatibility and migration decision before
rewriting existing canonical content. A newer configuration or unknown required
content version is a visible problem and preserves all files unchanged.

The schema does not import arbitrary Markdown outside `docs/`, migrate a
capitalized `Docs/` directory, infer IDs from paths, or infer ticket status from
filenames. Those actions require a later approved migration RFC.

## Contracts With Other RFCs

The Git workflow RFC consumes item kind and ULID to derive
`manyhands/<kind>/<id>` context branches. It creates and checkpoints only the
canonical paths defined here.

The repository/index RFC validates these rules while scanning primary and active
worktree contexts. It records a nonconforming problem without changing files.

The test and compatibility RFC MUST include fixtures for every required field,
unknown-key preservation, ID stability across moves and contexts, invalid
comments, and explicit repair of a marker-only document.

## Wave 1 Acceptance

Wave 1 schema work is complete when automated tests demonstrate that:

- A valid configuration, document, ticket, and threaded comment tree parse and
  round-trip without body or unknown-key loss.
- Tickets and documents retain the same ULID when copied into an editing
  context, and documents retain it after a path move.
- Invalid and marker-only content is visible as a problem and is never silently
  upgraded or omitted.
- Comment root and reply order is deterministic after a full index rebuild.
