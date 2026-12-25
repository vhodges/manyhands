---
id: 01MA8GN3BAMKYA5QK9P7Y765SW
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-20T01:22:03.439928955Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Filtered run 50533086071 (Tasks 5 to 8, `78e01508`): Linux x86_64, Linux aarch64 and macOS passed in full (vh-pb7rv's and vh-ve2se's fixes hold on GitHub's runners); Windows passed 1,049 of 1,064.

Owner decision in chat, 2026-12-19: (21) the entry-limit tests' Windows-only timeout rises to 60 minutes (four passed 20 minutes); Cycle 06 revisits.

Task 7c done (`66e6b154`): the 60-minute override; the `cli` text golden's Windows difference was only path separators in test support's scrubbing (fixed; the whole `cli` target passes); `retirement_f2_exact_current_mapping_is_not_caller_or_cached_authority` was not hung but too long for the SSH harness's fixed 100 s watchdog on Windows (17 worlds), so it is split into two cases with every assertion kept, a new kind of test edit for the owner at review. The CLI key verbs wait for the key-store diagnostic, which the next run will select by its right name. Review (Sonnet): approved.