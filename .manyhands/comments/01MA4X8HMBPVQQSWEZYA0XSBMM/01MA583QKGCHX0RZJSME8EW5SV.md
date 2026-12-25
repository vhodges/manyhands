---
id: 01MA583QKGCHX0RZJSME8EW5SV
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-18T18:55:02.301932273Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Evidence for this Cycle's time watch, from Wave 08 Cycle 04's inventory run (vh-bj81s, Build run https://github.com/vhodges/manyhands/actions/runs/50331970003, 2026-12-18): GitHub's Linux x86_64 runner ran every test about 1.83 times slower than in Cycle 03's Regression run 50295744610 (median ratio over 6,601 tests, the same in every binary, on the same runner image version), and the job hit its 165-minute timeout at test 8,016 of 9,010. GitHub's run times therefore vary by much more than the 20% this ticket assumes, and a budget of 1.25 times one measured run would have warned on an unchanged suite. The plan should set the budget from several runs, or compare against a measure less sensitive to the runner's speed (for example the SSH targets' share of the whole run, or each test's time relative to the run's median).