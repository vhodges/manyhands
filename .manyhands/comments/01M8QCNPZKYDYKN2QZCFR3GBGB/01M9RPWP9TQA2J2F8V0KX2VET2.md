---
id: 01M9RPWP9TQA2J2F8V0KX2VET2
item_id: 01M8QCNPZKYDYKN2QZCFR3GBGB
created_at: 2026-12-13T22:03:07.130038549Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: 9601fab0 (main f3c2035b merged).

Plan:
1. Extend `forge::recognise` (src/forge.rs) so the cloud forges' alternate SSH hosts count as their cloud forge: `ssh.bitbucket.org`, `altssh.bitbucket.org` (Bitbucket Cloud), `ssh.github.com` (GitHub), `altssh.gitlab.com` (GitLab). Web address and path rules stay as they are (cloud_address). All readers (link, default_integration, desktop preset) go through `recognise`, so they follow.
2. Extend the table-driven `recognition_and_default_mode` and the link test in src/forge.rs with the new hosts (including the port-443 `ssh://` form).
3. Run static gates and the fast tier.

Acceptance -> test: recognised with no [forge] table, pull-request default -> `forge::tests::recognition_and_default_mode`; link built on the cloud web address -> `forge::tests` link test. Library unit tests only, no SSH case.

— implementer, implementer, Hopper
