---
id: 01MAW47WF8NM3DZ3E1YJ5A2GR1
item_id: 01M73V3W43DSZSKXBV1Z0WKTWZ
created_at: 2026-12-27T16:09:50.639121347Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start: I read the code and stopped before writing anything, because this changes a published contract and the ticket leaves the shape open ("the error kind, or an equivalent stable discriminator"). I need a choice.

Finding: a Check now's failure is built in src/repository/mutation/bind/poll.rs (`stopped`, `RemotePollError::Transport`). Its `data` comes from `sync::host_data`, which returns the `synchronization_mutation` shape only for HostApprovalRequired and HostReplacementRequired. For every other transport kind, including HostVerificationUnavailable, ProtocolFailure and RuntimeUninitialized, `data` is null, so the envelope has only the code. The desktop's `check_now_failure` (src/desktop/services/poll_convert.rs) therefore returns None for `recovery_required` and `internal_error`.

Proposal (option A, my recommendation): add a new data shape `poll_failure` (a new MutationDataDto variant and schemas/v1/poll_failure.schema.json), closed object `{type: "poll_failure", error_kind: <snake_case name of SshTransportErrorKind, e.g. host_verification_unavailable, protocol_failure, runtime_uninitialized>}`. It is used by `poll once` when a transport error has no host data (host kinds keep `synchronization_mutation`). It carries only the kind, no message or path. It needs: the DTO and a stable kind-name table covering every SshTransportErrorKind, the schema, the `poll once` row in tests/cli/inventory.rs, a docs/RFC/cli-contract.md entry, replay and stored-record decoding for it, and a library test that the three kinds are distinguishable in a `poll once` envelope (acceptance 1). The desktop change stays a separate follow-up, as the ticket says.

Option B: add an optional `error_kind` to every envelope (envelope.schema.json). It is broader: it touches every command and every golden fixture. Option C: add `error_kind` to `synchronization_mutation` and fill it for all transport failures, which would also need host, port and fingerprint to become nullable and would break clients that read them as required.

Question: may I go ahead with option A (poll once only, new `poll_failure` schema), or do you want B or C, or a different discriminator? I will keep this ticket waiting until you answer.

— implementer, Hopper