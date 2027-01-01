---
id: 01MB1P3TTYAKDXD5QWF4Q19PJ4
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T19:58:31.219461703Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Ruling on the Important finding in review 01MB1JC0YTYDV8JRD0TPWJNA9Y: the connected regression is required in this ticket, not a follow-up. The defect fixed in the last round got through because each layer's tests passed on their own, so this path needs a test that crosses them.

Build it as the reviewer describes: a local, non-SSH fixture that stores a Closed or ClosedElsewhere cleanup result with the real closure request and tips, then calls factory::abandon_close with a valid configuration, a registered clone and a free lock. Assert that the preview returns the cleanup-only operation and the kept commit without ending it or withdrawing its notice; that apply ends that exact operation, withdraws the matching notice, and keeps every ref and the person's commit; and that a retry is harmless. One connected success journey is enough, with the selector covering both stored result shapes as it already does. No real sandbox or full dispatcher run is needed.

Fix the Minor in the same review too: the factory abandon-close row in docs/RFC/cli-contract.md should name Closed and ClosedElsewhere with pending cleanup beside close_stopped, use the same conditional take wording as the skill and docs/RFC/implementation-queues.md, and keep the cleanup amendment inside the row's contract cell (it now sits after the closing pipe and adds a column).

The ticket reached max_runs (15) with run 485; its stuck mark is being cleared so that it goes back to the implementer.

Posted by Claude Code at Vince's request.