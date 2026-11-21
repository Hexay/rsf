# deploy1 handover

Worktree /srv/agents/work/rf-deploy1; clone 26139947-deploy1, port 29840. Earlier checkpoints
(signs … fix-deploy9): see research/deploy-handover-1.md.

## TOP: B198 (fix-deploy12) not landed, probes≠ +2/+2/+1
- Run dirs: rustframework/out/b198-diag/<entry> and <entry>-base. The new mismatches are
  `AntiHack.TestIsBuildingInsideSomething` / `IsInsideMesh`, armed by fix-deploy12 (base has 0 probe hits).
- They are vanilla-only calls at doplace actions where ours already never reached DoBuild. In base,
  each of those actions is a vanilla-only `Planner.HasLineOfSight` mismatch: combat-bites-s4 7/7; base's
  LOS cluster went 10→3, so the newly armed probe now flags the action first.
  social-relationships-s2: 11 of 12 match this. #115 is a base "~" doplace. #167 is an ours-only playerattack.
- This is a pre-existing upstream placement divergence, not a fix-deploy12 regression. Proposed:
  `Regress-Accept: <entry>: AntiHack building probes newly armed; vanilla-only at doplaces already LOS-divergent in base`
  for combat-bites-s4, vehicles-gunpairing, social-relationships-s2 (needs main's OK; not pushed).
  Not itemized: the unequal +2/+1 and unpaired-vanilla +40/+33 counts.

## Siege deploy chain (fix-deploy10)
- hackcrate-loot (hunt-2/s7) #91–#115, #67/#108: ballista AreaCheck box 2 (0x68a30101) overlaps
  MLRS `Rotator/hRotator/vRotator/Shared_vrot_col` by 0.025 m in vanilla only; ours held the
  rotator colliders at the prefab pose. `vehicle/mlrs/colliders.rs::place` re-poses them on every
  realign (vanilla `physics.autosynctransforms` = next query sees it). Off the fixed grid
  (window replays) MLRS now runs `quiet_realign` (rotators + colliders, no casts/sends).
  differ 43 → 29, unpaired vanilla probes 1602 → 32; accepted (receiveaimdir cause #64 back,
  ballista 33521 aimDir now near vanilla). Pushed be5b0bfb.
- Evidence: vanilla scene dump `ORACLE=scene tools/physics-oracle.sh` (out/deploy1/scene-s7-end.txt).
- #47 extra "Not in terrain" toast: vanilla's failing mod is a SocketMod_Grouping (children
  wantsInTerrain=false, all 13 IsInTerrain true); CheckSocketMods takes the grouping's own
  (empty) message, so no toast. Ours kept the child's error.
- proj2-pitchsetter conn 3 #42 (missing spawn homing_missile_launcher) is a clock-phase cause:
  8 Hz player-update phase vs Time.time lag (owner gatherfarm30), not a missing call. Report t
  + 5.315 = tap t. Vanilla: DoPlace in 36.6868, the 0.125 s update (26237, 26291, launcher 35693
  first seen) out 36.6876 same frame; ours sends it 4.5 ms before the replayed DoPlace (5.3 ms
  early on the inbound offset +0.6157), so the spawn falls in #41. Ours' phase drifts −1.8 ms
  (32.9 s) → −4.3 ms (36.7 s). Not allow-listed. The stag row is gone.
- Open: #98 missing codelockedhackablecrate (pre-existing).

## ToggleNotify, inside check (fix-deploy11, fix-deploy12)
- EntityFlag_Toggle / ToggleNotify ported (rsf-deploy signs/io_flag.rs, server frame_io.rs), vectors.
- AntiHack.TestIsBuildingInsideSomething + IsInsideMesh (legacy, back-face raycasts in
  rsf-physics); inv3 #20 matches for real. Staged out/truth-stage/deploy1/monuments.json (m2 +
  bigmap, 38 roots); main installs it after batch 198.

## Deployable timers → lockstep's InvokeHandler (fix-deploy13, fix-deploy14)
- Mechanism: `deployable::ctx::{invoke, cancel, is_invoking, invoke_repeating, rearm}` go through
  `entity::invoke_lockstep`; a family's `Timer::method()` names the vanilla method (declaring
  type: split a kind when an override renames it, e.g. InvisibleVendingMachine.CompletePendingOrder),
  `Timer::ALL` lists the moved ones, `deployable::run_method` routes the handler back. `None` =
  stays on ours' clock. InvokeRepeating kinds: `ctx::invoke_repeating` + `ctx::rearm` in the run.
- Done: signs (SprayCan/FishMount/DeployedFigurine.ClearBusy), racks (Mannequin.ClearEquipping),
  electric (ComputerStation.GatherStaticCameras, ControlCheck; ours' no-node switch/button
  fallback deleted: every such class has an IO node), display (VendingMachine.FullUpdate,
  CompletePendingOrder ×2, ShopFront.CompleteTrade, StashContainer.RemoveFromNetworkRange + new
  Decay kill, DoorCloser.SendClose, Door.CloseRequest), RoomOcclusionManager.PortalStateVersion.
- Next, one commit each, merge master before each (invoke files are hot): media (PhoneController
  WatchForDisconnects repeating 0/0.1 on Telephone/MobilePhone, TimeOutDialing, TimeOutCall;
  BoomBox.DeductCondition repeating 1/1 — a component: vanilla sender type `BoomBox`, id = host net
  id; deployed boxes run it in rsf-io, ours' timer is the held box's; Megaphone.UpdateItemCondition
  repeating 0/freq), games (RustigeEgg.CloseEgg; SpinTick is Update, stays), farm (ClearPettedFlag,
  QueueHappinessTick repeating 10/1, ChickenCoop.ScheduleWorkQueue repeating, ExperimentComplete,
  ResearchAttemptFinished; RunUpdate/RainFactor/CreateStaticPlants are farming's), traps
  (Landmine.Arm/TryExplode/Explode, BearTrap.DelayedFire), elevator (Elevator.ClearBusy,
  ElevatorLift.ClearDirection, ElevatorStatic.ClearPowerOutput/UpdateFloorPositions: direct
  `Invoke::Deployable` sites in elevator/lift.rs, statics.rs; ElevatorStatic overrides ClearBusy).
  Candle.Burn is already on the handler; NPCVendingMachine.InstallFromVendingOrders has its own path.
- A/B recipe (out/deploy1/tim-tools/: dv.sh, do.sh, timcmp.py; paths inside are rf-deploy1's): vanilla `dv.sh <scenario> <frames>
  <name>` (det run, RSF_DET_INVOKEREG=1, out/deploy1/tim/v<name>); ours `do.sh <scenario> <name>
  <ours>` (lockstep + detfill/detids + its own bootpins, `rsf_server::invoke=trace`, lockstep=debug);
  `timcmp.py <v>/det-invokereg.txt <ours>/server.log '<regex>'` compares 'a'/'r' rows (method,
  sender, due, order; a cancel of a key not pending dropped, same-time cancel+add collapsed;
  `--raw` keeps all). Boot rows ('@' frames) are the start list: compare vanilla's 'N' rows with
  ours' `lockstep: start invoke` lines. Scenarios: data/scenarios/deployable-timers.txt (grow it
  per family; RPCs take `<player>|s:..|i:..|u:..|f:..|b:..` bodies, `MountPlayer` works on both),
  racks, electricity, vending, doors, io-devices2, farming-animals, traps, elevator-static.
- Seen, not mine: NPCVendingMachine.Refill one frame late in vending.txt; doors.txt closer Think
  1–2 frames early (door animation) and planted closer ids +6.
