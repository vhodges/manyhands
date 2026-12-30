---
id: 01MAW99QB8G6VJ54ZK6RGMJGGV
item_id: 01M67BN4C1SY2HQBGNE9NBYMW8
created_at: 2026-12-27T17:38:14.115439592Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Changes requested, addressed (commit "test: cover the host action of a comment's three publication sites").

- **Library coverage at all three sites, through the real reply.** The resume arm of `comment::resumed` is now `comment::stopped_by`, a plain function, so it is tested. `comment_tests::a_comment_whose_publication_stopped_for_an_untrusted_host_offers_the_host_action` is table-driven over `host_approval_required`/`host_replacement_required`: for `comment add` (`saved`) and a resume (`stopped_by`) it builds the envelope with `Reply::envelope` and asserts `host.approve`/`host.replace` first, with `authority` and `root`, then `request.retry` with the request's id. `conflict_tests::a_continuation_stopped_for_an_untrusted_host_offers_the_host_action` does the same for `conflict::published` through a real `ConflictResolveBinding` and `Reply::envelope`, no direct call of the action helper.
- **Recovery to publication.** The same request stays offered and its record accepted; the publishing after the host is taken is shown by the one SSH case for add and resume. The resolution site has no case that takes the host and publishes: it needs a conflict and an untrusted host together, which no cheap layer builds, so that part is shown there only as the offered action followed by the same request.
- **One SSH case.** The two are merged into `c4_comment_untrusted_host_offers_its_approval`: add stops and offers, a resume stops and offers, approve, the same add request publishes.
- **Missing area tests run** (devenv, `MANYHANDS_REQUIRE_SANDBOX=0`, `--all-features --locked`), green: `--lib repository::comment_publication` (46), `--lib repository::remote_closure_comment` (4), `--test comment_publication`, `--test read_comments` (24). Also green again after the change: `--lib repository::mutation::bind::` (86), `--test e2e` (5), `--lib factory::`, `mutation_remote c4_comment_` (36 cases), fmt, clippy `-D warnings`, check, check-toolchain, check-cli-no-gpui. Sandbox-dependent tests skip in the worker.
- Not run: the CI run, which follows publication.

— implementer, Hopper
