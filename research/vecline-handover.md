# vecline handover (port-class vector line, paused 2026-12-12)

Line detail (fixed fns, misclassed list, native fuzz method): research/vecline-port-handover.md on
fix-vecport / fix-vecport2.

## Branches

| branch | head | state |
|---|---|---|
| fix-vecport | 2c868ce6b | pushed (plain ship), queued: native AngleAxis Deg2Rad (T7), 7 fns / +39 vectors |
| fix-vecport2 | d4f6569ae | held for LANDED, then `tools/ship.sh --det` with its AB-Moves trailer |
| fix-vecport3 | 165358003 | unbuilt, unshipped: TrainCar/Strip below (skipped at wind-down) |

fix-vecport2: spawn `Quat` and building `geom` onto rsf-unity (native eulerAngles: foundation rot.y =
vanilla), stray hand-written native math swapped (GetDropVelocity, ThrownWeapon lift, player
transform.forward), BaseVehicle.TransformChanged per NetworkPositionTick (vectors 64 -> 157), placed
entities spawn with StoredRotation in the bundle (colliders posed by the quaternion).
Its first A/B (ab-runs/20261212-060633-3338435): live WORSE on 7; after d4f6569ae hang-spread and
drops-backpack are better outright. Still WORSE in probes: netids-spawnpins-s15 (345 -> 1742),
netgroup-anchorflip-s14, deaths-npchits-s14 (+1). Open: BallistaGun.ClampPitch's lift
(`UpdateManualAim`: mountAnchor y before/after MoveMountAnchor's SphereCast) parts by 1 ulp of the hit
y; A matched vanilla there. Bisect method: swap one `euler_angles` call site, `task regress -- <entry>`
(~10 min each); the building spawn site was the cause of the first part.

## Skipped at wind-down (port class, this line's)

- TrainCar.Save / MagnetCrane.Save: `GetNetworkTime` is BaseVehicle's `FixedTime`;
  entity/save.rs `stamp_times` wrote `Time.time` (fix: persist::clocks::fixed_time). On fix-vecport3.
- PlayerInventory.Strip: ends with `ItemManager.DoRemoves()`; combat/death.rs `strip` and
  npc/corpse.rs `strip` lacked it. On fix-vecport3.
- UpdateContainer per-container: fix-vecline1 (28499f3a1), not this line.

## Load-time port gaps (fix-clocks, det-q-mount, own draws only; work in this order, rsre emit first)

Ours makes none of vanilla's draws, so the state they set is missing. Ship each --det.

1. DecayEntity.ServerInit: 391. `decayVariance = Random.Range(0.95, 1)` on every ServerInit, restored
   entities too; ours (privilege/decay.rs `draw_variance`) skips `Disk` records and hashes the net id
   instead. Load draws before the start frame are initial state: pinned from the scenario's vanilla rand
   records (`rand::range`, as spawn_group/junk.rs does).
2. MetabolismAttribute.Reset: 52
3. PuzzleReset.ResetTimer: 50
4. IOEntity.Init: 21
5. BasePlayer.RefreshColliderSize: 8
6. BuoyancyPoint.Start: 6
7. NPCPlayer.ServerInit: 4
8. Load-time handler ticks: JunkPileWater.EnqueueNearPlayersCheck 8, BasePlayer.ServerFall 4

Dropped: the AutoTurret/NPCShopKeeper.ServerInit "over-draws" were a tap counting artifact (records span
nested children). Source: research/loadstream-handover.md on rf-detclocks2.

## Gotchas

- Placement writes the Transform's Euler; anything posing from it before StoredRotation exists gets
  `Quaternion.Euler(eulerAngles(q))`, not q. Pass rotation components in the spawn bundle.
- task stepdiff routes native icalls to rsf-unity's ports, so it can't find a native-math bug; fuzz
  against UnityPlayer.so instead.
- An A/B side replayed after a physics/truth install misses the wave seed; wait for LANDED.
