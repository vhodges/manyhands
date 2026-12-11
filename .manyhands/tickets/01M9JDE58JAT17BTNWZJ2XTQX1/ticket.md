---
slug: vh-vcc7m
id: 01M9JDE58JAT17BTNWZJ2XTQX1
title: Close inherited descriptors before the prepare and pack sandboxes
type: task
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Low priority; a follow-up of Wave 07 Cycle 07 (vh-pwd36), filed 2026-12-11 by the owner's decision at its review.

A file descriptor that the dispatcher (`manyhands-cli factory run`) inherited without close-on-exec reaches the `prepare` and `pack` sandboxes: the host spawns `launch` directly, `launch` executes bubblewrap, and bubblewrap passes the descriptor on. The harness's sandbox is not affected, because pasta closes every inherited descriptor before it runs its command (pinned by a row of `factory::host_tests::the_design_checkpoint`). `prepare` and `pack` run only the dispatcher's own code, which executes nothing else, and Rust, SQLite and libgit2 open their files close-on-exec, so this is defence in depth, not an open hole.

Fix: mark every descriptor from 3 up close-on-exec before the stage runs, either in `launch` (after it has opened the seccomp pipe and the info file and cleared close-on-exec on those two) or in `process::spawn`'s `pre_exec` with one `close_range` call. Either is a new call under the Cycle's design ruling R-2 (new `unsafe` only in `src/factory/process.rs`, each call approved), so the owner approves the call first. Add a `factory check` probe that fails when any descriptor above 2 is open inside the sandbox, and a row that holds a descriptor open across `factory run`'s spawn.

Recorded as a Known Limit in Cycle 07's Cycle document and in the RFC's Workers amendment (docs/RFC/implementation-queues.md); remove both lines when this is done.