---
id: 01MA6ZJ4VNFVTMPEX82C2T40ZN
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-19T11:04:06.306263Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
From Wave 08 Cycle 04's planning (vh-bj81s, 2026-12-19): the timeouts this Cycle sets from measured runs include the nightly Regression workflow's 165 minutes (`.github/workflows/regression.yml`) and Build's Linux x86_64 `regression_timeout`, which Cycle 04 may raise to 345 if a rerun of a cut-off run is cut off again (its decision 14). GitHub's Linux x86_64 runner ran every test about 1.83 times slower in Build run 50331970003 than in Cycle 03's Regression run 50295744610, on the same image, and that job hit 165 minutes at test 8,016 of 9,010: set the timeouts from several runs, not one.