# fix-detclocks2 handover (2026-12-10)

Follows research/detclocks-handover.md (boot save caches). Task: the det end save's 26
trash-pile item dataFloat rows; the portal timeAlive cache rebuild (open, below).

## Whole boot record (persist/boot_cache.rs)

fix-detclocks kept only the boot `SaveInfo` (clock) per untouched entity; ours still serialized
its live state. Vanilla's `_SaveCache` is the whole message as built at boot, so any state changed
after boot without `InvalidateNetworkCache` saves as at boot. Food: `FoodSpoilingWorkQueue.RunJob`
→ `DeductTimeFromFoodItem(..., setDirty: false)` ticks dataFloat with no MarkDirty, so vanilla's
container saves its boot spoil time. `boot_cache` now keeps each live saveList entity's boot-built
`ProtoEntity`; `persist::write::records` saves it while not invalidated. Gate unchanged
(`DetermConvars.seed`; switch to `determinism::det(world)` when fix-det's 1d1f266d3 lands).

## Proof

- Det A/B on one base (A = f6d7bb8b0 = master + fix-detclocks, B = this; out/rtsources/detAB2):
  det-ai-short 2289 → 2175 state≠, det-gather-nodes 2311 → 2196; prefixes 0/481, 0/1001 unchanged.
- A→B moves 114 / 115 rows, every one to vanilla's value (per-entity `statediff --show` vs
  det-end.sav): 26 trash-pile + 1 crate_shore dataFloat, 25 elevator.static.top floorList,
  14 sentry.bandit.static autoturret (+ aimDir ×3), 6 computer station bookmarks,
  1 relationship_manager playerID (gather-nodes). Countdown rows stay equal.
- Windows: ab-bytes on the 10 (list in research/detclocks-handover.md) — see the commit's
  AB-Entries trailer.

## Open

- halloweenportalentry genericFloat2 (timeAlive): vanilla rebuilds this portal's cache mid-run
  (27 InvalidateNetworkCache callers by xref; flags/pos unchanged; no SyncVars). Plan (main):
  calldiff probe out/detclocks2/portal-invalidate.toml (InvalidateNetworkCache, when.prefab
  "portal", `stack = 8`, `frame = true`) on a det vanilla re-run with det-record INPUT mode
  (fix-det's second push). Vanilla `stack` records unprobed managed callers, so no tap hook.
