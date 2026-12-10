# fix-detclocks handover (2026-12-10)

Tasks: det gaps 3b (DateTimeOffset.UtcNow) and 13 (Time.frameCount) on ours' side; the det
end save's loot countdowns 31.25 s (1000 frames × 1/32) off vanilla's.

## 3b / 13

Closed on ours' side by fix-rtsources; pinned by
`tests/server/unit/clock_domains.rs::lockstep_epoch_and_frame_count_are_detclock`:
- `persist::epoch_now` = 2026-01-01Z + 3600 + f/32 (DetClock OffsetUtcNow = Epoch.Current).
  Live DTO readers: Admin.mute, Arg.GetTimestamp, ServerUpdatePlayerMutes (all `users::now`).
  BuriedItems, missions, StorageMonitor, WipeTimer, Nexus: unported/unwired.
- `start::frame_count` = 2^24 + f: the terrain timeslice reads it. ItemModConsumeChance
  (`InitState(frameCount)`) is unported; the other frameCount reads are same-frame compares.
- No det entry reaches a ported reader (det-ai-short has no players; players aren't in the world save).

## Boot save caches (persist/boot_cache.rs)

Vanilla `Bootstrap` → `SaveRestore.GetSaveCache` builds every save cache once booted; a disk
save rebuilds only those `InvalidateNetworkCache` cleared. An untouched entity saves its clocks
as at boot (vanilla det-end countdown == world.sav value, bit for bit). Ours: `start::install`
builds the kept set (det runs only: `DetermConvars.seed`, i.e. `+rsf.detseed`; switch to
fix-det's `determinism::det(world)` when 1d1f266d3 lands), `net_cache::invalidated` clears,
`persist::write::records` saves kept entities with the boot `SaveInfo`. Recorded windows (also
lockstep) are untouched: they pin these fields from vanilla's saves.

## Proof

- Det A/B on one base (A = master cca36cd32, B = + fix-detclocks; out/rtsources/detAB):
  det-ai-short 2392 → 2289 state≠, det-gather-nodes 2414 → 2311; prefixes 0/481, 0/1001 unchanged.
  A→B moves 110 rows per entry, all clock fields. vs vanilla det-end.sav: 103
  countdownTimeRemaining rows equal (100 barrel/trash + 3 crate_shore); researchtable
  researchTimeLeft 31 s off → 12 ulps.
- Windows: ab-bytes on 10 (clocks3-loot-w8 life6-lifeclock-s2 ai9-bears inv3-corpseuids-s8
  social2-demolish-s30 occlseen-hunt-s2 hang-spread-s29 livestock-npcsub-det ai10-critters-mt
  combat7-woundedhold-s7): byte-identical.

## Open

- halloweenportalentry genericFloat2 (timeAlive): 7 s → 38 s off. Vanilla rebuilds that portal's
  cache mid-run; ours has no matching InvalidateNetworkCache (not in HalloweenDungeon/BasePortal;
  ours' dungeon port is unwired, its record advances in persist/clocks.rs). TODO(exact) there.
- trash-pile item instanceData.dataFloat (26 rows): unchanged by this fix; not investigated.
