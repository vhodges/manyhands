---
slug: vh-0tcrp
id: 01M7JJ02N7XR3T2D6XT7BMV7TE
title: Publication needs SSH with a Manyhands-managed key; support more transports, and the local-only follow-ups
type: defect
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A repository can only be added to Manyhands when its publication remote
(`publication_remote` in `.manyhands/config.toml`) has SSH-form fetch and push
URLs. Anything else, including an anonymous `https://` clone, is rejected as an
unavailable or ineligible publication remote (`publication_remote_eligible` in
`src/repository.rs`, over `configured_remote_endpoint` in
`src/repository/transport/endpoint.rs`). Transport support is SSH only, and
the SSH client needs a key.

Found 2026-11-16 while demoing the v0.2.0-rc.1 Homebrew install on a work
Mac. The work environment has no GitHub and no SSH keys, so the owner cloned
the Manyhands repository over anonymous HTTPS and could not add it, although
nothing in the demo needed to publish. Workaround: set `origin` to an
SSH-shaped URL and keep the HTTPS URL as a second remote for fetching. The
check only parses the URL, and it rejects `insteadOf` rewriting by design.

Two requests from the owner:

1. **A read-only or local-only way in.** Adding a repository should not need a
   usable publication remote or a key. Reading, browsing and local authoring
   have no need for one. Operations that publish (sync, comment publication,
   ticket close and promotion) should refuse with a clear answer that names
   the missing remote or key, not block the add. The same applies to a
   repository with no publication remote configured at all.
2. **More transports and authentication methods.** Support at least anonymous
   and token-authenticated HTTPS, `file://` and local paths, and SSH
   with an agent or no managed key, instead of SSH with a Manyhands-managed key
   only. Decide how credentials are stored, how host and endpoint trust work
   per transport, and what the privacy rules for output are for each. The SSH
   harness and its host-trust model are the starting point, not the limit.

To settle in planning: whether (1) ships alone before (2); how the committed
`publication_remote` name stays portable when one machine reaches the remote
over HTTPS and another over SSH; whether the eligibility check keeps rejecting
rewritten URLs; and which transports the SSH-harness tests must cover. Per the
Testing Strategy, only transport-dependent behavior gets an SSH case.

## After Wave 07 Cycle 03 (vh-fz92n, closed 2026-12-05 at `37b9855e`)

Request 1 is delivered for local-only use. `repo enable --local-only` registers a repository with publication off, a registry setting that is never committed, with no publication remote, key or host trust needed: it works in a clone whose configuration names a remote it lacks, an HTTPS remote, or no remote. In such a registration every write is local and nothing is left pending; every synchronization, poll, close and promote, and every other command that would contact a remote, answers `publication_off` (blocked, exit 3) with nothing written. `repo inspect` and `repo list` show the setting, and `context materialize` opens an item's worktree from a branch the clone already has.

What is left here:

- Changing the setting in place: today only `repo remove`, then `repo enable` with or without `--local-only`.
- The desktop showing or choosing the setting: it skips polling an off registration and shows nothing about it.
- Materializing from a remote-tracking ref: a person who fetched by hand first makes the local branch with Git.
- An ordinary enable (publication on) still needs an SSH publication remote and a key, as described above.
- Request 2: other transports (anonymous and token-authenticated HTTPS, `file://` and local paths, SSH without a managed key), with their trust, credential and output-privacy rules.
