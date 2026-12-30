---
id: 01MB15YEJPYT47GR99G3G4M96B
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-29T15:15:53.482098406Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review finding addressed (the symlink in the unrecorded-conflict proof; commit on the branch). Status was implementing.

- `give_up.rs`: the recomputation branch no longer reads a conflicted path with `std::fs::read`. It takes the no-follow, owned digest (`resolution::conflict_worktree_digest`, ancestors checked) and compares it with the digest of the recomputed expected bytes (new `resolution::worktree_image_digest`, the same wire format). A path replaced by a link, or any non-regular image, reads as no digest and the give-up is refused as unproven before any Git effect.
- Test: `an_installed_but_unrecorded_conflict_is_given_up` gains `LinkedToTheSameBytes` (unix only): the conflicted file replaced by a symlink to a copy of the same bytes outside the worktree; asserts a refusal, the link still a link, the index still conflicted and the merge metadata present.

Checks (Devenv, MANYHANDS_REQUIRE_SANDBOX=0): `cargo fmt`, clippy `--all-targets --all-features -D warnings`: pass. `--lib give_up` 8 and `--lib repository::remote::` 536, `--lib repository::integration` 5, `--test e2e` 5: pass. Other targets unchanged by this edit; the earlier review-ready runs hold. Not run: regression suite, CI.

Next: re-review.

— implementer, Hopper
