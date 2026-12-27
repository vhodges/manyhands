---
id: 01MACCM2QSJHYX82JPZ5DJGJDZ
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T13:28:33.70406434Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Progress (2026-12-21). The first trial, Build 50799268185, measured only its first build on each platform: the trial script reset Cargo variables to empty strings after it, so every later command failed. It did settle that Defender is off on the Windows runner (real-time scanning off, C:\ and D:\ excluded) and that D: makes 8.3 short names once `fsutil 8dot3name set D: 0` runs (`D:\a\_temp\MANYHA~1`). The script is fixed (`fae62a6a`, under re-review), and the owner approved re-running the whole trial (decision 18).

The filtered Windows run, Build 50799273445: four of vh-qvz7e's five tests passed alone; `quality2_f11_does_not_adopt_reclaimed_owner` failed after waiting 120 s for the first refresh to reach its persist hook, which it never did, so the cause is not speed. Owner decision 17: diagnose further. Numeric observations of each refresh's result and error kind are added (`568fcc04`, reviewed); the next filtered Windows run reads them.