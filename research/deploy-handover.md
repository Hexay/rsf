# Deploy handover (deployables, doors, deployable timers)

Worktree convention /srv/agents/work/rf-deploy1; clone /srv/agents/work/rust-builds/26139947-deploy1, port 29840
(det runs only). Finished checkpoints (signs … fix-deploy17): `git log -p -- research/deploy-handover*.md`.
Facts: docs/server/DEPLOYABLES.md (§ Families, § Signs … § Mailboxes); timer mechanism under Tools.

Work comes from `task port:queue` (callees first, `--ready`); ai, vehicles, electricity first. Hunt only for a
merge-blocking regression. Branch each fix from origin/master (not from wip-deploy18-games or fix-deploy17),
keep branches big, land in batched merge waves. Measure with `porttags progress --merges`.

## Start here

Deploy3 stopped on the 2026-11-21 plan change. Queue item 1 has an unbuilt start on pushed `wip-deploy18-games`
(c63f4dfc, on fix-deploy17): fix-deploy17 has landed, so cherry-pick c63f4dfc onto a fresh origin/master branch.

## Breadth

Branch fix-port-deploy (/srv/agents/work/rf-port-deploy). `task port:queue -- <s>` for turrets, doors, traps,
racks, ovens holds no row owned by those systems: what's left is owner `-` (Env methods) and `electricity`
(turret IO, the electricity agent's). 65 `/// port:` tags, none wired into rsf-server.
- New files: turrets/ (flame, gun_trap, auto, weapon, trigger), doors/{bounds, colliders, navgate,
  navgate_init, lifecycle}, racks/{held, spawn}, ovens/lifecycle, conditional_model.
- Env traits (108 methods): new TurretEnv/FlameEnv/GunTrapEnv/AutoTurretEnv, NavGateEnv, DoorLifeEnv,
  OcclusionEnv, HeldEnv, SpawnEnv, ConditionalEnv; OvenEnv +4 (defaulted).
- Exact pass: `doors::lifecycle::toggle_vehicle_push_boxes` duplicates `DoorEnv::toggle_vehicle_push_boxes`
  (push.rs still calls the Env one); server's holster.rs/door_colliders.rs inline what racks::held and
  doors::navgate now port. `impl Ret for u64` lives in conditional_model.rs.
- TODO(exact) (3): Mono float width of Matrix4x4 sums (doors/bounds.rs), Vector3.Distance
  (doors/lifecycle.rs), Vector3.magnitude (turrets/mod.rs).

## Exact pass

fix-exact-small (2026-11-21; playbook docs/server/EXACT-PASS.md). Lists: out/exactsmall/unverified-*.txt
(regenerate: scratchpad-style script over census + `git grep '/// port:'` + vectors + out/regress/*/coverage.json).
- Done: `rsf_vectors::cover` (rsf-deploy/-farm traced fns now hit regress coverage); ovens lifecycle
  (base/oven_life.rs), `BaseOven.PostServerLoad` split + vectors data/vectors/server/ovens-load (disk load of
  ovens.txt's end save: scenario ovens-load.txt, probe vector-probes/server/ovens-load.toml); conditional model
  through rsf_deploy (building/skin/conditional_env.rs).
- Door.ToggleVehiclePushBoxes duplicate: open. Moving the tag onto the wired base::door_push::toggle makes it a
  new port fn (lint wants server vectors) and no regress entry reaches it (Door.EnableVehiclePhysBoxes unhit), so
  master's unwired doors::lifecycle tag stays. Needs a doorpush capture with a server probe; vanilla's state is the
  TriggerNotify children's enabled/active, which the bench can't read today.
- Blockers (unwired breadth ports; each a behaviour-changing wiring push):
  - turrets (fix-wire-turret): AutoTurret OnEntityEnterTrigger/IsAuthed/Save_Interference/PostServerLoad/
    UpdateIdentifier/get_action* wired (byte-identical A/B). GunTrap/FlameTurret vectors from
    data/scenarios/deploy-turrets.txt; their server wiring is open. Prefab geometry (eye/muzzle locals, trigger
    collider) from turret-geom.txt: gun trap eye (0,0.914,0), muzzle (0,0.906,0.652), trigger a convex
    MeshCollider; flame eye (0,0.971,0), trigger sphere r 2.5 at local (0,0.971,3); both layer 18, interest
    131072. get_action* record no vanilla calls (no vectors possible).
  - turrets push 2 (GunTrap server wiring): drafted on local fix-wire-turret (deployable/turrets/, truth/turret.rs;
    queue after autoturret::update), compiles + clippy clean, NOT pushed. Both triggers are baked
    (`rsf-physics list --triggers --detail`, colliders5.trig): guntrap.deployed layer 18 convex Mesh 55,
    flameturret.deployed layer 18 Sphere r 2.5. World check `deploy_turrets_matches_vanilla` (tap
    ScenarioTurrets, ours events/turret_dump.rs; vanilla capture out/bench-gt/deploy-turrets) with the wiring
    cherry-picked: branch fix-bench-gt (not for merge). 485/740 lines identical. GunTrap: 3 lines left, ours'
    trigger contents land one frame early (g2 in=1 at f61, vanilla f62; g1 fires and is destroyed a frame
    early); `contents::trigger_contents` is instantaneous, vanilla's OnTriggerEnter lags the spawn. Occupants
    are any Player_Server capsule (NPC scientists carry `Npc`, not `Player`). FlameTurret: all 252 other
    diffs, no server state (push 3). Lands when both are fixed.
  - turrets bench: IdleTick interferers fixed (fix-bench: include.txt graphs `interferringTurrets`, recaptured);
    #1 (2 ulps targetAimDir) stays known. `BaseEntity.IsOnFire`, `HeldEntity.ServerUse`, `AutoTurret.Reload`
    (server weapon.rs) stay unreached.
  - doors (~21): fix-wire-doors (7d680841d, cfe9918ae) wired PutAnimatorToSleep (door_model::tick, AnimatorEnv
    on door_env::WorldEnv; hit by clocks2-warp-s13), gates.rs' BoundsEx.Transform onto doors::bounds
    (Matrix4x4 sums now double, as rsf_nav tile.rs), cover hits on RefreshNavAperture/Unregister. DoorLifeEnv is
    split into AnimatorEnv + GatesEnv + rest. Open:
    - Nav-gate measure (IsNavGate, InitializeNavGate, Snap/CaptureLeafRestSlabs, TryGet*Bounds/Union,
      MeasureLeafRestSlabs): host-only. Ours has no animator; gate geometry is truth doornav.json.
    - BoundsEx.Transform / RefreshNavAperture: wired, but no regress entry runs a navbuild tile build
      (CollectGateDoorsReaching unhit). Needs an ai entry with tile builds, or server vectors.
    - Door.DoServerDestroy → RustNavDoorGates.Unregister: behaviour push. Ours never unregisters a destroyed door
      (doorflags.rs keeps the entry). Needs an entry that kills a gate door. GatesEnv over DoorGates is the Env
      to write; the boat branch in on_door_toggled inlines Unregister.
    - `Door/AnimatedBuildingBlock.PostServerLoad`: secondary tags on door_model::server_init. Split them, then
      add a doors-load disk scenario + server probe (as ovens-load).
  - racks (10): Hand/Holster wired (entity/holster_env.rs HeldWorld; hit by dropmove-holster-s3, msgs-holster-s36).
    UpdateShieldState left unwired on purpose: no regress entry wears a shield, so a set_held call would record
    the tag with its shield branch never run. HeldWorld already implements backpack/wants_shield_on_back
    (truth PrefabInfo.can_be_used_with_shield, ItemDefinition.shield). Wiring needs a shield scenario first:
    a player with a shield (ItemModShield item) in wear slot 7 and a canBeUsedWithShield weapon, equip/holster,
    `client.shieldonback` both ways, plus a server probe on HeldEntity.UpdateShieldState. Also port
    UpdateHeldItemVisibility's `IsShield && IsDeployed` hand rule then. WeaponRack/HitchTrough ServerInit/spawn
    ports unwired; `HitchTrough.Save` marked, no entry has a trough: racks-saves.txt capture + a vector runner case.
  - traps: `BuildingBlock.set_wallpaperID/2`: ours has no wallpaper (block Load drops the ids).

## Tools

- Timer mechanism: `deployable::ctx::{invoke, cancel, is_invoking, invoke_repeating, rearm}` go through
  `entity::invoke_lockstep`; a family's `Timer::method()` names the vanilla method (declaring type: split a kind
  when an override renames it), `Timer::ALL` lists the moved ones, `deployable::run_method` routes the handler
  back; `None` = stays on ours' clock. InvokeRepeating kinds: `ctx::invoke_repeating` + `ctx::rearm` in the run.
- Timer det A/B (out/deploy1/tim-tools/: dv.sh, do.sh, do-args.sh, timcmp.py, phone-probes.toml; paths inside are
  rf-deploy1's): vanilla `dv.sh <scenario> <frames> <name>` (det run, `RSF_DET_INVOKEREG=1`, out/deploy1/tim/v<name>);
  ours `do.sh <scenario> <name> <ours>` (lockstep + detfill/detids + own bootpins, `rsf_server::invoke=trace`);
  `timcmp.py <v>/det-invokereg.txt <ours>/server.log '<regex>'` compares 'a'/'r' rows (`--raw` keeps all). Boot
  rows ('@') = start list: vanilla 'N' rows vs ours' `lockstep: start invoke` lines.
- Scenarios: data/scenarios/deployable-timers.txt (grow it per family; RPC bodies `<player>|s:..|i:..|u:..|f:..|b:..`,
  `MountPlayer` works on both), racks, electricity, vending, doors, io-devices2, farming-animals, traps,
  elevator-static.
- LOS debug: `rsf_server::building::los` logs "LOS blocked: leg N … collider (layer, owner)" (los.rs `log_blocker`).

## Live queue

1. Timers onto the handler, one family per commit, det A/B each, merge master first (invoke files are hot):
   - games: RustigeEgg.CloseEgg (SpinTick is Update, stays).
   - farm: ClearPettedFlag, QueueHappinessTick repeating 10/1, ChickenCoop.ScheduleWorkQueue repeating,
     ExperimentComplete, ResearchAttemptFinished (RunUpdate/RainFactor/CreateStaticPlants are farming's). Needs a
     farm scenario: coop + `rsf.plant` simplechicken.entity, ServerPetChicken, workbench1 RPC_BeginExperiment,
     research table DoResearch with an item in slot 0 (ours' rsf.give into a research table is untested).
   - traps: Landmine.Arm/TryExplode/Explode, BearTrap.DelayedFire.
   - elevator: Elevator.ClearBusy, ElevatorLift.ClearDirection, ElevatorStatic.ClearPowerOutput/
     UpdateFloorPositions (direct `Invoke::Deployable` sites in elevator/lift.rs, statics.rs; ElevatorStatic
     overrides ClearBusy). Candle.Burn is already on the handler; NPCVendingMachine.InstallFromVendingOrders has
     its own path.
   - Open question: `invoke_lockstep::repeat` returns -1 for every `Invoke::Deployable`, so a repeating deployable
     timer pending on ours' clock when the handler starts (loaded save) becomes a one-shot start row and its
     `rearm` is a no-op. Check the 'N' start rows on a save holding a coop or a playing boombox first.
2. Harness: 2 of 8 RoomOcclusionManager.OnPortalStateChanged vectors skip: a pre door open and not Busy (flags 8)
   can't be built without its animation starting. Needs a bench way to set a settled-open door (animator asleep).
3. Recapture social-relationships-s2 / combat-bites-s4 / vehicles-gunpairing with the tap spawn record
   (fix-deploy15, SpawnTap.cs), then drop fix-deploy12's accepts (fb7e27dc trailers: junkpile 25081 pinned at
   boot; vanilla spawned it at ≤60.97 s). 45/187 regress entries lack uid_base. Merge-blocking only if they flip.
4. Open, not started: hackcrate-loot #98 missing codelockedhackablecrate.

Parked (hunt-era, not deployables): "DoPlace: not the active item" in combat-bites-s4 conn 1 (giveid into a full
inventory); player 23918 bleeds to death in ours in social-relationships-s2 (vanilla's bleeding stops after 3 hurts);
NPCVendingMachine.Refill one frame late in vending.txt; doors.txt closer Think 1–2 frames early.

## Gotchas

- A det capture that spawns needs `RSF_DET_RANDLOG=1` (census), or ours' spawn groups and draws (phone numbers)
  part at f32. A scenario edit before f32 changes census draws (read phone numbers from probe
  `TelephoneManager.GetUnusedTelephoneNumber`).
- `+rsf.trace` without a capture dir writes trace.jsonl in the worktree root: delete it. `rsf.end` flushes the
  probe/trace writers.
- Negative result: timing a uid by its first-seen neighbours (replay world.rs `bracketed`) is wrong: first sight
  is only an upper bound. It moved 831 pins the wrong way (combat-bites-s4 probes≠ 3221→3291). Use the spawn record.
- Det A/Bs: re-measure after merging master (fix-npc65 moved scenario::frame after autoturret/sam update); don't fit.
