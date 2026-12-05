---
id: 01M90E79XVTPZHT50M6HF83QDD
item_id: 01M90DGN5GWQ2Q4WH0PQQAT96V
created_at: 2026-12-04T11:49:53.548493745Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-04.

Owner decisions: (1) use GPUI's file chooser, as Add repository does, with a help line saying keys are usually in ~/.ssh and how to see it when the chooser hides it. The alternatives were a second chooser library (rfd) that can open in ~/.ssh, and no help line. (2) Choosing the private key through Browse… fills an empty Public key file field with the private key's path plus .pub when that file exists.

Design: docs/plans/2026-12-04-key-file-browse-design.md (managed document 01M90DW1GGRDEXTWDSQNHDDPA5), approved by the owner 2026-12-04, published at 24f8aa69.

Implementation plan: docs/plans/2026-12-04-key-file-browse-implementation.md (managed document 01M90E660BDRMZXDS3RDJ0ZDYP), draft for the owner's review, published at 71d5e652. Two tasks: the Browse… buttons with their notes and help line, then the .pub fill. Waiting on the owner for: the plan's addition to the design (a public path the page filled itself follows a new private choice, or empties), edit E-1 to sharing_and_keys_by_keyboard (adds a keyboard Browse… step, changes no assertion), and the execution method.

Tests run so far: none. No code has changed.