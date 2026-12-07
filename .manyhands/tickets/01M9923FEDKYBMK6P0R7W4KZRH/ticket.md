---
slug: vh-5gfee
id: 01M9923FEDKYBMK6P0R7W4KZRH
title: Configurable document roots, and drop the whole-checkout marker scan
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A refresh of a repository at work reported a `source_unreadable` problem at a path outside `docs/` and `.manyhands/`. Nothing there was unreadable: the marker scan that looks for managed files outside the canonical paths ran past its entry budget. Owner direction, 2026-12-07: a managed file outside the document root is not something Manyhands needs to find, so drop the scan; and let a repository name its document root, with more than one root per repository.

## Current behaviour

Evidence at main `fc563743`.

- `collect_managed_out_of_path_sources` (`src/repository/discovery.rs:1780`) walks the primary checkout's whole working tree on each refresh. It skips `.git`, symbolic links, paths Git ignores and the canonical directories (`docs`, `.manyhands/tickets`, `.manyhands/comments`, `.manyhands/worktrees`), reads the front matter of every `.md` file it meets, and collects those that declare `manyhands_managed: true`, so that validation reports them as out of path.
- It lists directories through `read_marker_directory`, which is `read_document_directory`, so it uses the `docs/` bounds with its own counter: `MAX_DOCUMENT_DIRECTORY_ENTRIES` (1,024 through v0.2.2, 100,000 on main since `fc563743`, vh-nm6hs) and `MAX_DOCUMENT_DIRECTORY_DEPTH` (16).
- An overflow is stored as a `source` problem (`src/repository.rs:8834`), which reads back as `source_unreadable` with the guidance "Make the file readable, then refresh the index." Its message is "the docs directory exceeds the bounded canonical source traversal limit" whatever directory it was listing. The walk then stops, and nothing says it was cut short.
- In this repository the walk sees about 2,715 entries outside the canonical directories, and the index held such a problem at `tests/cli` from a refresh before `fc563743`. A larger repository can pass 100,000.
- The document root is `docs/`, fixed in code: the literal or `DOCUMENTS_DIRECTORY` appears in 23 non-test source files across discovery, the read side, document mutations, promotion, context retirement, the folder bridge and the desktop.
- The canonical-content RFC (`docs/RFC/canonical-content-and-comment-schema.md`, "Validation and Recovery") says the scanner MUST report "Content outside an allowed canonical path". The walk exists to meet that.

## Direction

1. `.manyhands/config.toml` names one or more document roots. With none named, the root is `docs/`, so existing repositories behave as they do today.
2. Discovery reads documents only under the configured roots. The whole-checkout marker scan is removed, and a managed file outside every root is not reported.
3. Every place that assumes `docs/` takes the configured roots instead: document create, move and promote, folders, the read side's completeness checks, context retirement and the desktop's document tree.

## To decide in planning

- The configuration shape, and whether naming roots needs a new `format_version`, so that an older build refuses the repository instead of ignoring roots it cannot read (pull-request mode took this route with version 2).
- Path rules for a root: relative, no `..`, not under `.manyhands/`, and whether roots may nest or overlap.
- What happens to documents under a root that is removed or renamed in the configuration. Today the marker scan would report them; without it they drop out of lists, so the configuration change may be the place to warn.
- Whether `document move` may move a document between roots.
- The amendments: the canonical-content RFC's validation rule and document paths, the CLI contract's path rules, and Wave 07 Cycle 04's design note (D-2) that agent files must not carry `manyhands_managed` because of this scan (the definitions reader still refuses the key, so nothing breaks).

## Acceptance criteria

- A repository with no roots configured lists, creates, moves and promotes documents under `docs/` exactly as before.
- A repository configured with two roots lists, creates, moves and promotes documents in both.
- A refresh reads nothing outside the configured roots and the managed directories, and records no problem there, however many entries the rest of the checkout holds.
- No canonical Markdown or Git state is rewritten by the change.

## Related

- `01M5MHQ184BBWEM4N12JNMNVYQ`, "Discovery's marker scan stops in the build folder and reports it as unreadable": the same scan. Its ignored-directory part is already fixed on main (the walk skips paths Git ignores); this ticket supersedes the rest.
- `01M4EHGE9TMR99VYZC184J9XEC`, "Discovery entry caps are reached by ordinary use": the bounds in general. vh-nm6hs (`01M96RNMVGCTGS9SNQDJ15F9ZM`) raised them to 100,000.
