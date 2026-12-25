---
id: 01M9TN3SJW5JJNXVGE39B3N3P0
item_id: 01M9T47MZME0WYWYZYV59Q8NEE
created_at: 2026-12-14T16:10:35.419780136Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Outside the factory (AGENTS.md, "Factory workers": a `src/factory/` change has its factory tests run outside before approval), on this branch at `4f1a4394`, on defiant, where the real sandbox starts: `devenv shell -- cargo test --all-features --locked --no-fail-fast --lib -- factory::run_tests:: factory::rails_tests:: factory::dispatcher_tests:: factory::until_tests:: factory::restart_tests:: factory::clear_tests:: factory::end_to_end_tests::`, the modules that drive the dispatcher's loop: 37 passed, 0 failed, none skipped, including the new row of `factory::run_tests::the_tick_with_runs` and the real-sandbox `factory::end_to_end_tests::sandboxed::a_sandboxed_run_publishes`. 1060 s with the build (918 s of tests, with three factory runs going on the same machine). Ready for the owner's approval.