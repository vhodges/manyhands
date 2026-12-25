---
id: 01MA810Z59HH2B7BB7VBB5FCHN
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T20:48:55.744404093Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 9 done, 2026-12-19 (`6d48b906` to `a7794546`; the ledger has the detail): the Windows and macOS lint errors of vh-g2tw6 and vh-fq505 gated to the platforms that use them or fixed (and 41 more Windows ones in Unix-only desktop tests, found by compiling Linux with Windows' `cfg` flipped); Build's and Regression's suite steps run only after a successful toolchain check (vh-2cp89); ten small items carried from earlier reviews, among them the clone-then-retire test now setting `core.autocrlf=true` in its own clone, so CI guards Task 4's fixes. Task review (Sonnet): one Important finding (a widened module-level `expect`), fixed in one round. Build `suite=ci` on all platforms is the check that Windows and macOS lint clean. Filtered run 50533086071: Linux x86_64, Linux aarch64 and macOS passed; Windows still running.