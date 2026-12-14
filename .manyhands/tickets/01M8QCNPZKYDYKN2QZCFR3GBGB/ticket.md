---
slug: vh-gpypt
queue: implementation
priority: 3
assignee: Vince Hodges <vince@imbas.ca>
id: 01M8QCNPZKYDYKN2QZCFR3GBGB
title: Bitbucket Cloud's ssh.bitbucket.org remote is not recognised, so pull-request mode builds no link
type: gap
status: merge_ready
project: manyhands
team: core
closed_at: 2026-12-13T23:26:12Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
Pull-request mode builds no pull request link for a Bitbucket Cloud remote on `ssh.bitbucket.org`. Found 2026-11-30 by the owner on 0.2.2, switching an existing repository to pull-request mode with `remote select`: the setup's answer printed `open a pull request from manyhands/setup/<id> into <primary>` and no URL. Bitbucket Cloud now serves Git over SSH from `ssh.bitbucket.org` (`git@ssh.bitbucket.org:<workspace>/<repo>.git`), while its web address is still `https://bitbucket.org`.

Cause, as of main `54e47e5c`: `forge::recognise` (`src/forge.rs:78`) names a forge from the remote only when its host is exactly `bitbucket.org`, `github.com` or `gitlab.com`. Any other host gives no forge unless a `[forge]` table names one, so `pull_request_link` builds no URL.

Everything that reads the recognised forge has the same gap: the link is null in the setup answer, `ticket close`, `document promote`, `item sync`, `ticket show`, `document show` and `repo inspect`; `repo enable` with such a remote and no `integration` chooses direct mode instead of pull request (`default_integration`); and the desktop's Add repository does not preset "By pull request" and asks for the forge's kind and web address.

Other alternate SSH hosts of the cloud forges likely have the same gap: `altssh.bitbucket.org` (port 443), `ssh.github.com` (port 443) and `altssh.gitlab.com` (port 443). Planning decides which to recognise. Each keeps the cloud forge's usual web address and the same `<owner>/<repo>` path.

Workaround, from the code, not run: set `"forge": {"kind": "bitbucket-cloud"}` with no `web_url` through `remote select` (in a pull-request repository it goes through a setup branch). With the kind set, `url` uses `https://bitbucket.org` and the remote's path: `https://bitbucket.org/<workspace>/<repo>/pull-requests/new?source=<branch>&dest=<primary>`.

Expected: a remote on `ssh.bitbucket.org`, and on whichever other alternate hosts planning picks, is recognised as its cloud forge with no `[forge]` table: the link is built, `repo enable` suggests pull-request mode, and the desktop presets it.

Acceptance: extend the table-driven recognition and link tests in `src/forge.rs` with the new hosts (a library unit test, per AGENTS.md Testing Strategy; no SSH case). Shared library code, so the fast tier.
