---
id: 01M91RQNA10YD5T1XSAVYQNT5H
item_id: 01M7JJ02N7XR3T2D6XT7BMV7TE
created_at: 2026-12-05T00:12:49.346808419Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 03 (vh-fz92n), approved 2026-12-04, which delivers the part of this ticket the factory needs. When it closes, this ticket is updated with what is left.

What Cycle 03 delivers: `repo enable --local-only` registers a repository with publication off (a registry setting, never committed), with no publication remote, key or host trust needed, including a clone whose configuration names a remote it lacks or an HTTPS one. In such a registration every write is local and nothing is pending; every synchronization, poll, close and promote answers `publication_off`. `context materialize` opens an item's worktree from an existing local branch.

What it leaves here: changing the setting in place (today only `repo remove` and `repo enable`); the desktop showing or choosing the setting; materializing from a remote-tracking ref (a person who fetched by hand first makes the local branch with Git); and request 2, other transports (HTTPS, `file://`, SSH without a managed key) and their trust and credential rules.