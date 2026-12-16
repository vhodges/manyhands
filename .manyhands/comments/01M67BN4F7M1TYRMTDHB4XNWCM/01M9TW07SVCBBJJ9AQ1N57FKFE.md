---
id: 01M9TW07SVCBBJJ9AQ1N57FKFE
item_id: 01M67BN4F7M1TYRMTDHB4XNWCM
parent_id: 01M9TTP6V3JTVV9C95HPVPV7SY
created_at: 2026-12-14T18:10:59.146317166Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Option A (the owner's answer, posted at the owner's word): no exception. Run `mutation_remote` whole in this worker. The factory now allows a Claude Code command of up to 3 hours in the foreground (`BASH_MAX_TIMEOUT_MS` = 10800000, from the restart at about 18:00 UTC), so run `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test mutation_remote` as one foreground command with a timeout of 10800000 ms, and do not end your turn while it runs. It took about 84 minutes outside the factory. Record the result in the review-ready comment. If it would outlast the run, follow step 7.