# Electricity handover (fix-io25)

Branch `fix-io25` (worktree `/srv/agents/work/rf-io6`) = fix-io24 cd9583ad + io26. IO ports:
`cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph.
Earlier work: git history of this file.

## Done

- io25 (fix-io24): rsf-physics `box_cast(_all)`; vending drone R3 by BoxCast +
  OnPhysicsNeighbourChanged; TeslaCoil.OnRepair; repro verb `rpcx`; StorageMonitor.
- io26: FogMachine / SnowMachine (`rsf-io fog.rs`, host `io/fog.rs`: fuel mirror, UseItem, R5
  on panel close, SetFogOn/Off through the graph); NeonSign (`rsf-io neon.rs`, host
  `io/neon.rs`: sign state mirrored, frame changes back via `Io::neon_frames`).

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io25`, install 26139947-io, port 29315)

Scripts teleport to -256,440 themselves; run with `--reset` (fresh kit has the wire tool).
Wire steps need the bot within reach of both ends (a refused wire shows as
`WireStarted … refused: near false` in ours' server.log only, and vanilla refuses too).

| script | result | vanilla evidence |
|---|---|---|
| io-vend-drone | 0/19 | IsVendingMachineAccessible false under a foundation, true in the open |
| io-vend-neighbour | 0/19 | DoUpgradeToGrade → OnPhysicsNeighbourChanged 1, re-check (R3 unchanged) |
| io-clock-alarm | 0/27 | DigitalClock.Ring 1 (12:02 active rang, 12:03 inactive not) |
| io-clock | 0/23 | (fixed prefab `electric.digitalclock.deployed`) |
| io-tesla-repair | 0/34 | the swing repaired nothing in vanilla: OnRepair not live-checked |
| io-fog | 2/29 (clear's wildlife: chicken, debris) | StartFogging 2 (0 s, 59 s); fog machine state equal |
| io-snow | 0/26 | StartFogging 1 |
| io-neon | 0/25 | UpdateFromInput slot 0 / 2, SwitchToNextFrame 13, SetAnimationSpeed 1; sign equal |
| io-storage-monitor | 0/33 | DoDeploy_Slot 1, OnContainerChanged 2; state: outputs' niceName ("Power Out") absent in ours |

Over a machine the upgrade is refused (IsUpgradeBlocked: the machine in the deploy volume);
beside it, it goes through.

## Open (next)

- StorageMonitor save: both outputs' `niceName` missing in ours' state (vanilla "Power Out" /
  "Passthrough"; truth has them). Lead: `base/deployer.rs spawn_child` treats every slot deploy
  as a lock (inserts `LockState` + `BaseFlags::default()` on the monitor). Tried (2026-11-18,
  reverted): `LockState` only for `BaseLock`, `OwnerId` otherwise → inputs' niceName went
  missing too, plus `ownerInfo.steamid` and `ownership.reason` ("ownership.spawned", vanilla's
  `OnDeployed` from the item) absent. So the IoProto template is not what loses the names; look
  at what writes `ioEntity` / owner info for a deployed child (lock save? the replay's state
  normalization of empty strings?) with `replay statediff` on `r*/replay/ours.end.sav`.
  Only `box.wooden.large`-type containers are `isMonitorable` (not woodbox).
- TeslaCoil OnRepair live: why the hammer swing doesn't repair (aim? cooldown?).
- R3 flip on a neighbour change (a block destroyed over a machine): only the no-flip path is
  live-checked.
- FogMachine: motion mode CheckTrigger (+ its Random.Range draw), PostServerLoad,
  SnowMachine TriggerTemperature. NeonSign: SetFrame on a textured frame not live-checked
  (no textures in the script).
- ElevatorStatic not started: monument-only (office / dilapidated static lifts), needs a
  monument scene on bigmap to check.
- IndustrialStorageAdaptor; large: IndustrialConveyor, IndustrialCrafter. Campfire
  WaterPurifier, AudioVisualisationEntity R8-rising `Client_PlayAudioFrom`, Gearbox clan score.

## Installs

- None pending (io25's extra.json with storagemonitor.deployed is installed).
