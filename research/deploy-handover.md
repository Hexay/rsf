# deploy handover (deploy3, from deploy2)

Worktree /srv/agents/work/rf-deploy1 (branch fix-deploy17); clone 26139947-deploy1, port 29840
(det runs only, none left running). Earlier checkpoints (signs … fix-deploy9): research/deploy-handover-1.md.
Scratch logs: out/deploy2/ (retry-los1, regress1-4), out/deploy1/ (build-media, prepush17, test17).

## Live queue (deploy3 stopped on a user plan change, 2026-11-21)
1. Games/farm/traps/elevator timers onto the handler (§ Deployable timers below has the
   method list). Unbuilt start: pushed `wip-deploy18-games` (c63f4dfc, on fix-deploy17):
   games Timer::ALL/method (CloseEgg), farm ALL/method + HappinessTick/CoopSunCheck as
   invoke_repeating + rearm, egg lines in deployable-timers.txt. Not done: a farm scenario
   (coop + `rsf.plant` simplechicken.entity, ServerPetChicken, workbench1 RPC_BeginExperiment,
   research table DoResearch with an item in slot 0; ours' rsf.give into a research table is
   untested), traps, elevator. Open question: `invoke_lockstep::repeat` returns -1 for every
   `Invoke::Deployable`, so a repeating deployable timer pending on ours' clock when the handler
   starts (a loaded save) becomes a one-shot start row and its run's `rearm` is a no-op. Check
   the 'N' start rows on a save that holds a coop or a playing boombox before relying on it.
2. Harness: open-not-busy door bench gap (§ Harness below).
3. Not deployables (keep): "DoPlace: not the active item" (giveid into a full inventory),
   player 23918's bleeding death in social-relationships-s2 (§ fix-deploy16 #1).
- A/B tools: out/deploy1/tim-tools/ (dv.sh, do.sh, do-args.sh = do.sh + extra server args,
  timcmp.py, phone-probes.toml). Capture with `RSF_DET_RANDLOG=1` (§ fix-deploy17 gotchas).

## fix-deploy16 #1: doplace LOS divergence (NEXT 1) = boot-pinned junkpile 25081
- social-relationships-s2 conn 1 #34: ours LOS false. New debug `rsf_server::building::los`
  "LOS blocked: leg N … collider (layer, owner)" named junkpile_i 25081 (World layer 16), the
  pile fix-deploy12's accept describes (vanilla spawned it at 61.7 s, ours pinned it at boot).
  The same pile started player 24030's NoClip/too_far cascade (1875 tick rejects, 488 NoClips):
  conn 5 #74-77 "movement antihack" doplaces.
- Tried and backed out (negative result, coordinator-rejected): replay world.rs `bracketed`
  timed a uid lying between two in-life first-seen uids by its neighbours (net ids only grow).
  It gave social-relationships-s2 differ 231→83, but the time is wrong. The vanilla probe's
  `BaseEntity.InitEntityLinks` puts uid 25104 at 60.97 s, so 25081 spawned ≤60.97 s, while the
  bracket said 61.73 s. A first sight is only an upper bound, and the rule needs GROUP_SNAPSHOT.
  Timing join-burst uids by their neighbours also moved ours' uids (combat-bites-s4 probes≠ +68).
- Real fix: recapture these windows with the spawn record (tap-bin rebuilt at adbc4a14). The
  rigorous `uid > uid_base` rule is already in `runtime_world_since`; 45/187 entries lack
  uid_base, including social-relationships-s2, combat-bites-s4 and vehicles-gunpairing.
- Kept: the LOS blocker debug line (los.rs `log_blocker`).
- Remaining NEXT 1 rejections are not deployables: "DoPlace: not the active item" (combat-bites-s4
  conn 1: ours' inventory.giveid 1459828804 at #76 gives nothing, likely a full inventory;
  social conn 3: player 23918 bleeds to death in ours, vanilla's bleeding stops after 3 hurts).

## fix-deploy17 (deploy3): media timers on the handler — done
- PhoneController.WatchForDisconnects/TimeOutDialing/TimeOutCall, BoomBox.DeductCondition,
  Megaphone.UpdateItemCondition. deployable-timers.txt grew a media section (held boombox,
  megaphone, two powered telephones: ring-out, answer, hang-up, leave). Det A/B
  (out/deploy1/tim/vmedia2 vs media2-t): 15/15 media rows, 11/11 older-family rows, raw too.
- Gotchas: a det capture that spawns needs `RSF_DET_RANDLOG=1` (census) or ours' spawn groups
  and draws (phone numbers) part at f32. tb's number 25466718 is the census draw; a scenario
  edit before f32 changes it (read it from probe `TelephoneManager.GetUnusedTelephoneNumber`).
- `rsf.end` flushes the probe/trace writers (fix-io41's `probe::trace::finish`; deploy17's
  duplicate helper dropped at the merge). Ours' `+rsf.trace` without a capture dir writes
  trace.jsonl in the worktree root: delete it.

## TOP (resolved): B198 (fix-deploy12) not landed, probes≠ +2/+2/+1
- Run dirs: rustframework/out/b198-diag/<entry> and <entry>-base. fix-deploy12 newly arms
  `AntiHack.TestIsBuildingInsideSomething` / `IsInsideMesh` (base: unarmed).
- combat-bites-s4 = vehicles-gunpairing (same window, identical probe totals). Every ours AntiHack record
  equals a vanilla one by value (240 ⊂ 276). There are 36 vanilla-only records: 18 doplaces (TestIsB + IsInsideMesh),
  7 of them first-per-action, all base vanilla-only `Planner.HasLineOfSight`. The +2 unequal (action keys 51, 453)
  comes from anonymous (ent/user null) IsInsideMesh records. Vanilla has two DoPlaces in one tick (users 4 and 0),
  and they land in different action windows; ours' identical records land in one window. The values are equal,
  so this is an attribution artifact.
- social-relationships-s2: 11 vanilla-only rows at base-LOS doplaces. The ours-only row (report #167, key 166) is
  ours' extra placement at deployPos (-579.0, 3.048, 527.2). Base already flags it as an ours-only
  HasLineOfSight (key 598); vanilla has no call there.
- +1 unequal (social): junkpile 25081 (unsaved prefab) was spawned by vanilla at 61.7 s (uid in the pinned
  25004–25092 burst, first sent at 100 s), but the pin builder (tools/replay world.rs `fresh`) puts it at boot.
  So ours' IsInsideMesh at 11.47 s hits its mesh 76. Oracle (`.backfaces`, out/deploy1/oracle-im) answers
  Terrain only over the pile on window.sav. All three entries are accepted in fb7e27dc's trailers.
- Uid-neighbour inference was tried and dropped: `at` is first-seen, an upper bound only, so it moved
  831 pins in combat-bites-s4 the wrong way (probes≠ 3221→3291).

## NEXT 0: fix-deploy15, an always-on tap spawn record
- tap BaseNetworkable.Spawn postfix line (t, uid, prefab, load) in tap.jsonl; capdiff loader accepts it;
  world.rs takes `at` from it. Measure the per-spawn cost on a busy vanilla boot.
- Revisit: when social-relationships-s2 / combat-bites-s4 / vehicles-gunpairing are recaptured with it,
  drop fb7e27dc's accepts (junkpile 25081 at boot).

## Harness: open-not-busy door bench gap
- 2 of 8 RoomOcclusionManager.OnPortalStateChanged vectors skip: a pre door open and not Busy (flags 8)
  can't be built without its animation starting (ours ends at 8200). Needs a bench way to set a door's
  settled-open state (animator asleep).


## fix-deploy15: tap spawn record
- tools/tap SpawnTap.cs: `{"t","kind":"spawn","id","prefab","load"}` per BaseNetworkable.Spawn
  (RSF_TAP_SPAWNS=0 disables); ~8 µs/spawn measured on a doors boot (1000 records, 8.1 ms).
- `rsf_net::tap::Line::Spawn`, `capdiff::session::load_all`, replay `world::apply_spawn_times`
  (life.rs + multi_pins.rs) override the first-seen `at` guess. Old captures keep the guess.
- Revisit on recapture: fix-deploy12's B198 accepts (junkpile 25081 pinned at boot).
- Det A/Bs: merge master first (fix-npc65 moved scenario::frame after autoturret/sam update);
  re-measure, don't fit.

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
