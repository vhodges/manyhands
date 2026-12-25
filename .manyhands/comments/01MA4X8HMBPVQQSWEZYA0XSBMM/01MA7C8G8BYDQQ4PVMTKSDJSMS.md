---
id: 01MA7C8G8BYDQQ4PVMTKSDJSMS
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-19T14:46:02.320805596Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Baseline for this Cycle's time watch, from the first nightly Regression run under nextest on main, https://github.com/vhodges/manyhands/actions/runs/50478434908 (2026-12-19, `6921dafe`): the job took 122 min (build 7.8 min, tests 111.6 min); 9,007 of 9,010 passed, the three failures being Cycle 04's (vh-pb7rv's two, vh-ve2se's). Seven tests passed past nextest's 120 s slow warning: `desktop::view::item::edit_tests::a_large_body_opens_in_the_editor` 352 s (the nearest to the profile's 600 s hard stop), and six factory tests, `factory::restart_tests::each_step_finishes_once` 267 s, `factory::act_tests::the_close_action` 261 s, `factory::run_tests::after_a_run_publishes` 201 s, `factory::rails_tests::the_rails` 174 s, `factory::clear_tests::clearing` 151 s and `factory::run_tests::after_a_run_checks` 132 s. The next longest were `desktop::view::workspace::resolve_sheet::tests::focus_around_the_resolve_sheet` 109 s and `repository::local_sync::spec_tests::quality::quality_completion_revalidates_all_dispositions_after_index_boundaries` 102 s.