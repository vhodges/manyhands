---
id: 01MAX0YRCHWG1EQ0EX1FYBCDB0
item_id: 01MAQ890A7ZFTC6DTD80T9N9CJ
created_at: 2026-12-28T00:31:40.225518149Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Paused for the owner: this is a new mechanism (a pause reason, a harness-level pause, a new notice), and the ticket leaves three choices to the design. I have not written code. My proposal for each, to confirm or change:

1. Scope of the pause. Proposal: every agent of the refused harness (for Claude Code, implementer and closer), since they share one kept login, and a pause of one would let the other burn two runs per ticket on the same refusal. The alternative, only the refused agent, is simpler but repeats the stall for the sibling agent.

2. Lifting without a new sign-in (a provider outage, a false refusal). Proposal: the pause lifts at the next `factory login` of that harness, and also by a new `factory resume --harness <name>` style command (or the existing clear verb extended to take a harness). Which: a new verb, extending `factory clear`, or sign-in only?

3. Forged refusals (decision 15). Proposal: accept it. A worker that forges its harness's error event can pause every agent of that harness until the operator signs in or resumes. The design says so, and the one notice names the harness and the run that reported it. Should recognition require anything more, such as only an error event with no commits in the run, or only a run that ended within N seconds of start?

Also: should the run that was refused count as `no_change` (as now, with no stuck mark) or not count at all? Proposal: not count, and the ticket stays ready for the next run after the pause lifts. And should the same pause cover the transient network failure the ticket mentions (EAI_AGAIN, runs 191 and 194)? Proposal: out of scope; propose it as a follow-up.

Default patterns: OpenCode `provider.auth` or a 401 in the error event; I would add Claude Code and Codex messages after reading how rate_limit_patterns is defined in src/factory/config.rs, unless you want a different set.

— implementer, Hopper