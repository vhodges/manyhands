---
slug: vh-bd835
deps:
- 01M91AMB7EBV4A8Z83CFEEZSVY
wave: '07'
id: 01M9G1YMTA33WMHZV6S7N52DBG
title: 'Factory sandboxes: a cgroup of their own with memory and process limits'
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Follow-up from Wave 07 Cycle 07 (vh-pwd36), its decision 14 of 2026-12-10: the factory's sandboxes have no resource limits and share the dispatcher's cgroup, so a harness that exhausts memory can have the dispatcher's whole scope killed (on the owner's machine, systemd-oomd ends the terminal's session with it).

Scope: give each sandbox a cgroup of its own with memory and process (task) limits, set in `factory.toml`, for example through a systemd user scope or delegated cgroups; decide what a run that hits a limit ends as; `factory check` reports whether limits can be applied on the machine.

Depends on Cycle 07 (its sandbox host). Plan it with the planning-a-cycle skill against current main.