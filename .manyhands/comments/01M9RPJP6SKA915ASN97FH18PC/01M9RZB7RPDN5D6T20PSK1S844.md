---
id: 01M9RZB7RPDN5D6T20PSK1S844
item_id: 01M9RPJP6SKA915ASN97FH18PC
created_at: 2026-12-14T00:30:52.820829181Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Question for the owner before any code: which rendering of the queue show ticket row do you want?

(A) Leave the field out when the ticket is not closing, and print the word `closing` in its place when it is. Example: `... worker=Hopper  closing  <root>  <title>`.

(B) Replace `closing=` with one field on every row: `state=open` or `state=closing`.

My recommendation is (A): it removes the noise from most rows, and the rare closing row stands out. (B) keeps the row's field count fixed, which is easier for a script that splits on two spaces. `--json` stays as it is either way. The test will go in `src/bin/manyhands-cli/human_tests.rs`, as the ticket says. Setting `waiting`; I take it up again once your answer is in a comment.

— implementer, implementer, Hopper