# Electricity handover (fix-io24)

Branch `fix-io24` (worktree `/srv/agents/work/rf-io6`) = fix-io23 eac2f7ea + io25 commit. IO
ports: `cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph.
Earlier work: git history of this file.

## Done (io25)

1. rsf-physics `box_cast` / `box_cast_all` (`Physics.BoxCast(All)`, additive): meshes by PhysX's
   SAT `triBoxSweepTestBoxSpace` port (`narrow/box_cast.rs`, BV4's shrinking reach and `mOffset`
   prefilter, back faces culled `>=`); box/sphere/capsule/hull/heightfield triangles by GJK
   advancement (PhysX runs `gjkRaycastPenetration` there: ~1e-5, not bit-exact); a collider
   overlapped at the start is not reported. Tests: `narrow::box_cast::tests`,
   `world::tests::box_casts_*`. Docs: PHYSICS.md § API.
2. VendingMachine R3: real BoxCast; `OnPhysicsNeighbourChanged` from `notify_neighbours`
   (`stability/queue.rs`, after GroundWatch) re-checks, a flip re-invokes FullUpdate 0.2 s.
3. TeslaCoil.OnRepair (`combat/repair.rs` below-max branch → `io::tesla::on_repair`).
4. Repro verb `rpcx <prefab> <Type.Method> <hex>` (raw proto body; REPRO.md).
5. StorageMonitor: `Kind::StorageMonitor` (`rsf-io storage_monitor.rs`), host poll
   (`io/storage_monitor.rs`: parent LootInventory (uid, amount) diff per frame → OnContainerChanged),
   `Slot.StorageMonitor` in `has_slot` (`isMonitorable`), extra.json gets
   `storagemonitor.deployed` (`tools/bake-all.sh`). Not live-checked: needs the staged extra.json.

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io25`, install 26139947-io, port 29315; down)

Probes added to `data/probes-io.toml`: IsVendingMachineAccessible (ret), VendingMachine.
OnPhysicsNeighbourChanged, TeslaCoil.OnRepair, DigitalClock.Ring / RPC_SetAlarms.
Run these with `--reset` (fresh kit has the wire tool); they teleport to -256,440 themselves
(`--reset` respawns the bot at a random spawn, often under the bandit camp sentries).

- `io-vend.txt`: 1/28 differ (vanilla player killed by a scarecrow: noise); vending state equal.
- `io-vend-drone.txt`: 0/19 differ; vanilla IsVendingMachineAccessible false,false under a
  foundation and false,true in the open; R3 equal.
- `io-clock-alarm.txt`: 0/27 differ; vanilla 1 `DigitalClock.Ring` (12:02 active rang, 12:03
  inactive did not). io24's `io-clock.txt` spawned `digitalclock` (resolves to nothing: its
  0/17 checked no clock); fixed to `electric.digitalclock.deployed`, not re-run.
- `io-tesla-repair.txt`: 0/34 differ, 18 Discharge, but the hammer swing repaired nothing in
  vanilla either (no OnRepair hit): OnRepair is not live-checked.

## Open (next)

- StorageMonitor live check after the extra.json install: box + `socket`/deploy of item
  1149964039 onto it, wire, `fill` the box. Deploy goes through `Deployer.DoDeploy` → slot 7.
- VendingMachine OnPhysicsNeighbourChanged live: entity.spawn runs no NotifyNeighbours; needs a
  block destroyed / upgraded / rotated next to a machine (BuildingBlock / DoServerDestroy).
- TeslaCoil OnRepair live: find why the swing didn't repair (aim? cooldown?).
- GroundWatch.PhysicsChanged (StagedResourceEntity) is not a broadcast site here yet.
- NeonSign IO (UpdateHasPower R9, UpdateFromInput frame pick + animation invoke, DesiredPower,
  SetAnimationSpeed restart; frame/speed state lives in `rsf-deploy signs::Neon`), FogMachine /
  SnowMachine power, IndustrialStorageAdaptor; large: IndustrialConveyor, IndustrialCrafter;
  ElevatorStatic not started.
- Campfire WaterPurifier (no Construction in truth), AudioVisualisationEntity R8-rising
  `Client_PlayAudioFrom`, Gearbox clan score.

## Install at merge

- `out/building/26139947/extra.json` ← staged `out/staging/io25/extra.json` (the six existing
  prefabs identical; adds storagemonitor.deployed: toSlot 1, slot 7).
