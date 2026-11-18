# Electricity handover (fix-io27)

Branch `fix-io27` (worktree `/srv/agents/work/rf-io6`) = fix-io26 7a1d162c + io27, origin/master
merged. IO ports: `cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph,
BASE.md (Deployer row). Earlier work: git history of this file.

## Done

- io25/io26: see git history (vending R3, tesla repair, fog/snow/neon, storage monitor).
- io27: `Deployer.DoDeploy_Slot` ports create → parent → OwnerID → OnDeployed → Spawn
  (`lifecycle::server_init` was never run: the storage monitor had no IoProto, so no niceNames;
  `LockState` only for `BaseLock`, `OwnerId` otherwise). Disk `ownerInfo` from Placed / OwnerId /
  LockState; CodeLock.Save `pv` and KeyLock.Save `keyLock.code` on disk (`base/lock_save.rs`).
  FogMachine motion mode (SetMotionDetection, UpdateMotionMode draw, CheckTrigger via
  `Env::fog_motion_sees`), PostServerLoad (skipped in replayed windows: `persist::live_snapshot`,
  also used by boat_load). SnowMachine TriggerTemperature follows R10 (`base/heat.rs`; baked
  offsets now rotated into world axes). RandTap site `FogMachine.UpdateMotionMode`.

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io25`, install 26139947-io, port 29315)

`up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --probes data/probes-io.toml`.
Scripts teleport themselves; run with `--reset`.

| script | actions | state | vanilla evidence |
|---|---|---|---|
| io-storage-monitor | 0/32 | monitor equal (niceNames, ownerInfo, ownership) | DoDeploy_Slot 1 |
| io-lock-deploy (new) | 0/24 | code + key lock equal (pv, keyLock.code, ownerInfo) | — |
| io-fog-motion (new) | 0/23 | fog machine equal | UpdateMotionMode 2, CheckTrigger 19, StartFogging 3 |
| io-vend-flip (new) | 0/19 | machine equal | Accessible false/false at spawn, then false/true + OnPhysicsNeighbourChanged on demolish |
| io-snow-temp (new) | 0/28 | with staged extra.json: player temps ≤ 1 ulp (-20 °C items), metabolism ≤ 377 ulps; without: off | SnowMachine.EnableFogField 1, WorkoutTemperature 33 |

Leftover diffs in these runs are background (hot-air balloon, frogs/sheep, turret effects,
player metersWalked / persistantData).

Gotcha: `spawn` faces the bot, so a prefab's "ahead" points at the bot's spot.
DoTick jitter (`keyed_range`) is unpinned in replays: repeating randomized IO invokes drift in
phase (fog-motion's end wait keeps R6 phase-safe).

## Open (next)

- TeslaCoil OnRepair live: why the hammer swing doesn't repair (aim? cooldown?).
- NeonSign SetFrame on a textured frame not live-checked.
- FogMachine/Snow PostServerLoad not live-checked (needs a lockstep boot from a save).
- ElevatorStatic: monument-only, needs a monument scene on bigmap.
- IndustrialStorageAdaptor; IndustrialConveyor, IndustrialCrafter; Campfire WaterPurifier,
  AudioVisualisationEntity R8-rising `Client_PlayAudioFrom`, Gearbox clan score.

## Installs

- `out/staged/io27/building/26139947/extra.json` → `out/building/26139947/extra.json` (adds
  `snowmachine.prefab`'s TriggerTemperature; otherwise identical). Needed for io-snow-temp.
