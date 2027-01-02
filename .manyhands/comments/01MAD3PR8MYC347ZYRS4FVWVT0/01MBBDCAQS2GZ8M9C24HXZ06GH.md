---
id: 01MBBDCAQS2GZ8M9C24HXZ06GH
item_id: 01MAD3PR8MYC347ZYRS4FVWVT0
created_at: 2027-01-02T14:38:13.921966892Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Build `suite=regression` run 53303904121 (2027-01-02, all platforms, on vh-hwf8k's branch at 7e86b45c4: main 2231f94f1 plus test-code compile fixes that change nothing compiled on Linux) failed these, each once. The Linux ones passed in main's Build run 53295746779 earlier the same day.

- Linux x86_64 `factory::host_tests::a_run_and_its_stages` (job 4/5): "K-7 the harness: launch cannot open its info file: the run ended Failed(PrepareFailed), not Failed(HarnessFailed)".
- `factory::host_tests::a_rate_limit_ends_the_run`, new to this ticket, on both Linux x86_64 (job 3/5: "the event and 40 more lines on its stream end Exited(1): pack did not run after the harness") and Linux aarch64 (job 3/5: "the event and exit 1 end RateLimited: the run ended Failed(PrepareFailed), not RateLimited"), panicking at `src/factory/host_tests.rs:6276`.
- Linux x86_64 `bin/manyhands` `desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt` (job 3/5): "timed out waiting for the key to hold its repositories back" (`src/desktop/services/scheduler_support.rs:161`). It is one of closed vh-ewntb's six.
- Windows `bin/manyhands` `desktop::services::preempt::tests::preemption_table` (job 3/6): "Requeue: an Ok did not end it", a cancel seen twice, as in this ticket's first record.

Windows' other four failures in that run are filed as vh-hc0bp (`01MBBDBRRKFS9EQ2Z6012T0V97`).