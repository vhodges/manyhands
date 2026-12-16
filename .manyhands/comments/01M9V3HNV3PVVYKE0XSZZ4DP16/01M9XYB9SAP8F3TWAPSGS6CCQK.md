---
id: 01M9XYB9SAP8F3TWAPSGS6CCQK
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T22:49:43.406834258Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside check of the review fixes, on this branch's published head `15ed6ed2` (main merged in, including vh-ry2xa's `read_contract` fix `0e8d0cfb`), outside the factory: `--test cli` whole, 557 passed (`inventory::every_verb_s_data_has_an_output_schema_and_its_goldens_match_it` now passes); `--test read_contract` whole, 75 passed (the enumeration count agrees); `--test mutation_contract` 53 passed. Both failures noted in 01M9XQ5YGJ74MRHVAF5B6M0JZK are gone.