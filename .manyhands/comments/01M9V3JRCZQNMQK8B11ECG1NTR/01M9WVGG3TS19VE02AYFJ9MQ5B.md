---
id: 01M9WVGG3TS19VE02AYFJ9MQ5B
item_id: 01M9V3JRCZQNMQK8B11ECG1NTR
created_at: 2026-12-15T12:40:48.26566682Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Paused before implementing: Option 1 needs a decision on a mechanism, which I should not guess.

What I found: `comment add` and `ticket save` run the closed-ticket guard (`refuse_closed_ticket` -> `ticket_guard::require_ticket_open`, src/repository.rs) against LOCAL Git only: the local primary tip, and in direct mode the context branch tip. Nothing fetches before the local checkpoint. The first fetch is the child synchronization AFTER the comment is committed, and its closure refusal (`primary_closure_push_refusal`, R-30) comes after the `remote_branch_deleted` check, which is how the comment was left committed on vh-w4cqb's branch.

So 'answers ticket_closed before anything is committed, after the fetch' needs a NEW network step before the checkpoint, on the write path of `comment add` (src/repository/comment_publication.rs, before `checkpoint_comment_locally`) and of `ticket save` (`save_authoring` in src/repository.rs). Questions:

1. Fetch failure or no network (host approval needed, unlock_required, offline, SSH down): refuse the write, or skip the check and write locally as today (publication stays pending)? Refusing makes every offline comment/save fail; skipping leaves the hole open whenever the fetch cannot run.
2. Which commands: `comment add` only (the reported case), or `ticket save` too? The ticket text says 'a comment or save'. Note `ticket save` does not publish today, so a fetch there is a new network cost on every save.
3. Scope of the fetch: a full pull-only synchronization of the primary (reservation, safe points, observation batch, may fast-forward local main), or only a fetch of the primary ref into its tracking ref, read for closure without touching local main? I propose the second: smaller, no reservation, no change to local branches. It needs a new transport call besides `fetch_exact_advertised`.
4. In a repository with no publication remote (or factory `publication_off`), I propose the check is skipped, as there is no remote main to show a closure.

Defaults if you just say 'go': fetch failure skips the check (writes stay possible offline; the later sync still refuses), both commands checked, ref-only fetch of primary, skipped with no remote. Tests would be library unit tests with a local file:// remote, no SSH case.

No code changed; the branch is unchanged.