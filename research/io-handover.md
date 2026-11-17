# Electricity handover (fix-io23)

Branch `fix-io23` (worktree `/srv/agents/work/rf-io6`) = fix-io22 3a307ae7 + io24 commit. IO
ports: `cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph.
Earlier work: git history of this file.

## Done (io24)

1. LaserDetector (`rsf-io laser.rs`, host `io/laser.rs`; beam trigger box + interest layers from
   the bundle via `rsf-assets-scan --prefab`): OnFlagsChanged → VisibilityCheck (host CanSee).
2. TeslaCoil (`tesla.rs`, host `io/tesla.rs`): DesiredPower/UpdateFromInput/Discharge; CanDischarge
   polled per frame from health.
3. FluidSwitch (`fluid_switch.rs`): IOStateChanged, SetSwitch (virtual `virt::set_switch`),
   gravity source, R6 disregards gravity, off blocks liquid.
4. DigitalClock (`clock.rs`, host `electric/clock.rs`): TOD OnMinute (`TodClock::frame` now
   returns AddHours' minute events; TimeCurves split to `metabolism/tod_curve.rs`), alarms
   RPC/Save/Load, Ring/StopRinging RPCs.
5. NPCVendingMachine = `Kind::Plain` (ioEntity on its wire). VendingMachine R3 (DroneAccessible)
   at ServerInit (`display/vending_drone.rs`, swept-box overlap for the BoxCast).

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io24`, install 26139947-io, port 29315; down)

Up: `repro up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --world bigmap
--probes data/probes-io.toml` (probes now include LaserDetector, TeslaCoil.Discharge,
FluidSwitch.IOStateChanged).

- `io-laser.txt` (`--rally -256,440`): 0/29 differ, vanilla 11 VisibilityCheck/CanSee, 3
  OnObjects/OnEmpty; no laser/light state diffs.
- `io-tesla.txt` (default rally): 0/26 differ, vanilla 52 Discharge; coil and player health equal.
  At `--rally -256,440` vanilla's player took unexplained damage at 2 s (no Discharge) — avoid.
- `io-fluidswitch.txt`: 0/36 differ, 13 IOStateChanged; no switch/barrel/pump diffs.
- `io-clock.txt` (`--rally -256,440`): 0/17 differ; no clock diffs (no alarms: script can't send
  RPC_SetAlarms' proto, so Ring/OnMinute aren't live-checked).
- `io-vend.txt`: 0/28 differ, vending machine state equal (R3 now matches).
- Shared noise in these windows: the bot's held-item entities missing, vehicle-module decay health.

## Open (next)

- DigitalClock alarms live check: needs a repro verb for a proto RPC arg.
- Campfire WaterPurifier: not live-checkable — truth building.json has no Construction for
  waterpurifier.deployed (item deploys via `generic_deploy (obsolete)`); maybe unobtainable.
- StorageMonitor: needs container add/remove/stack callbacks across the inventory code.
- TeslaCoil.OnRepair; VendingMachine OnPhysicsNeighbourChanged re-checks of R3.
- NeonSign, FogMachine/SnowMachine power, IndustrialStorageAdaptor; large: IndustrialConveyor,
  IndustrialCrafter; ElevatorStatic not started.
- AudioVisualisationEntity R8-rising `Client_PlayAudioFrom`; Gearbox clan score.

## Install at merge

- No truth changes.
