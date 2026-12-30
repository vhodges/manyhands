---
id: 01MAX0E8RBNC6B6TV4XV8BVN38
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-28T00:22:39.937151267Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Pausing for the owner before any code: this is a new mechanism and a recovery-contract change, which the ticket itself says needs planning and review (I suggest `planning-a-cycle`). I have read the ticket, the owner's decision of 2026-12-27 (a new factory verb, not an extension of `operation abandon`) and the person's comment 01MAW3Z5D7GA5ZGJD3RZEEGMQC. I take the verb as decided, so I do not recommend rolling this into `operation abandon`. I changed no file.

The choices the plan must settle, each with my recommendation:

1. Name and shape. Recommend `manyhands-cli factory close abandon --ticket <id>` (or the factory's existing verb group, if it has one): confirmable, with `--prepare` showing what it will undo and leave, and refusing to run while the factory is running (`factory_running`), as the other factory verbs that touch `<factory>/data` do. Is that the shape you want?

2. What it undoes. Recommend: end the closure operation and its child records in the factory registry, and leave the ticket's primary, the published tips and the ticket's own branch untouched. It must never merge, publish, or remove the ticket's branch or worktree. Is removing the registry record the whole undo, or should it also delete a checkpoint commit the close made on the clone?

3. How the clone returns to the published tips. Recommend that the verb resets the clone's primary and the ticket branch to the tips the close's request carried (the published ones) only after checking that the clone holds nothing but what the close added, and refuses with the difference otherwise. That is a reset of local history in the factory's own clone, which the factory rules otherwise forbid for a worker, so I need your OK that the verb, not a worker, may do it.

4. How the ticket is approved again. Recommend that the verb sets the ticket back to the status the close was approved from, so that a person sets `merge_approved` again, rather than the verb restoring approval. The close's approval is void once the primary moved. Which status do you want it left in (`review_passed`, `changes_requested`, or the one held before `merge_approved`)? Also: should the dispatcher's one-time `close:` notice be allowed to be sent again for a new close after an abandon?

5. What `factory status` and the `close:` notice say. Recommend that the `close:` notice names the verb as the third choice beside resume and leave, and that `factory status` lists an unfinished close with its ticket, its stop reason and the verb. Shall the RFC text of Cycle 06c and `docs/RFC/cli-contract.md` change in this ticket? I would add the verb's row there and leave the `operation abandon` row as it is.

6. Which closes it reaches: only a factory close (its request carries tips) after its checkpoint, any stop reason, or only the non-transient ones named in the ticket? Recommend all stops after the checkpoint, with a refusal if the operation is still live.

Once you answer, or a plan is approved, I will resume with tests first: a library unit test over the registry record and the reset in `src/factory/`, one CLI test in `--test cli factory::`, and the update of `act_tests.rs`' close-notice table. Follow-up outside this ticket, for a person to file: none yet.

— implementer, Hopper