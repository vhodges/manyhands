---
id: 01M992AHEEYWYGEYTN4VH432HP
item_id: 01M5MHQ184BBWEM4N12JNMNVYQ
created_at: 2026-12-07T20:15:07.213071082Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Superseded by vh-5gfee (`01M9923FEDKYBMK6P0R7W4KZRH`), "Configurable document roots, and drop the whole-checkout marker scan" (owner, 2026-12-07). The part of this ticket about directories Git ignores is already fixed on main: the marker scan skips ignored paths. vh-5gfee removes the scan itself, and with it the mislabelled overflow problem and the silent stop.