# fix-emit handover (committed emit pipeline)

## Wind-down, 2026-12-12 (fix-emitscale3 … fix-emitall)

The emitted bodies run against fix-autoprobe's `out/autoprobe/vec-er` + `vec-near` (560 fns, 2700 vectors).

### Final count

- **118 fns pass all their vectors via emit** (vec-er alone: 100).
- Emitted pass/fail/skip: 644 / 17 / 2039.
- Hand ports: 264 / 41 / 2395.
- 69 of those 118 fns (400 vectors) pass where the hand port passes fewer of them. They are the wire-in candidates.

Before the step-1 and with_emitted fixes, the same run counted 35 fns (vec-er only).

Regenerate the counts with:

```
EMIT_EXTRA="out/autoprobe/vec-er out/autoprobe/vec-near" task emit:gen
RSF_EMIT_DIRS="<abs>/vec-er <abs>/vec-near" cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture
```

Each fn's line ends `emit pass/fail/skip [p, f, s]`. A fn passes all when `f = s = 0`.

### Shipped

| Branch | What it does |
|---|---|
| fix-emitscale3 | Routed callees record their receiver. Adds `EMIT_EXTRA` and the per-fn emitted pass/fail/skip line. |
| fix-benchpre | Bench pre-state fixes, see below. |
| fix-emitwire | Wires the candidates in, see below. |
| fix-emitall | `ServerPort::with_emitted` now covers every table tag, not only tags that have a hand invoker. Before this, 1284 vectors of unported fns never ran their emitted body. |

fix-benchpre covers:
- non-player `Weight` and `unHostileTime`
- player `_health` and `lifestate`
- the estimatedSpeed, estimatedSpeed2D and currentTimeCategory watch fields. estimatedSpeed2D is now stored, which supersedes Batch 3's "2D derived" below.
- `default_fields!` accepts the default value on an entity without the host
- the sleeper's ServerFall flag. This overlaps fix-vecbench's `hold_server_fall`; keep theirs, which sets the flag only.

fix-emitwire covers:
- NPCVendingMachine.get_CurrentEraRestriction, World.get_Procedural and NPC(Simple)MissionProvider.ProviderID/ProviderPosition now run their emitted bodies.
- Several hand ports renamed their params to vanilla's names so the bench can run them. `data/emit/extra-fns.txt` keeps the extra fn set across regens.

### Left, by vectors (vec-er + vec-near skips; the log lists only the top 40 reasons, so these are lower bounds)

- **614: pre fields "not settable"** (no watch entry). The largest groups:
  - 407: `HasBrain` across 12 or more NPC and animal types (Sheep 76, Cow 65, ScientistNPC 52+16, TunnelDweller 40, ScientistNPC2 38, CH47 25, Frog 21, Scarecrow 20, Rabbit 17, …)
  - 109: `pitchClamp` (BaseMountable, BaseVehicleSeat, RHIB)
  - 84: `allowedContents` (RidableHorse, InvisibleVendingMachine)
  - 22: `HotAirBalloon.safeAreaOrigin` ("not a BaseVehicle")
- **220: emit-unbound members.** The largest are:
  - TerrainMeta.get_Position 62
  - QuaternionExtensions.Subtract 20
  - entity handle Obj (set_OwnerID) 20
  - ObjectWorkQueue / PersistentObjectWorkQueue ShouldAdd 38
  - BaseEntity.get_IsNpc 18
  - BaseEntity.ToPlayer 14
  - BaseVehicleModule.get_FirstSocketIndex 12
  - RoomOcclusionManager.OnFillerChanged 12
  - LivestockAnimal.GetNeed 12
  - hit handle Obj 12
- **141: no this.** Plain-class `this` with no entity: the ItemMod.* family (OnParentChanged 16, OnItemCreated 13, OnVirginItem 11, …) and ItemModEntity.ParentToPlayer 18.
- **47: no Gen2 brain** for RustNavMeshAgent's class in rsf.ai data.
- **28: no Rust type** for a param or return: BoundsEx.InnerDistToEdge2D 20 and GamePhysics.TraceRealm 4.
- **Wire-in:** the 69 candidates. Fns already wired or renamed in fix-emitwire are excluded. A hand port that takes a non-entity struct can't just delegate to its emitted body; those include AutoTurret.HasTarget (`&Brain`), JunkPile (kind), SpiderWeb/Sail (flags) and BoatBuildingStation (state).
- **Bind handles queued, not started:** rank these by vector count before doing them.
  - `H::Server` (Net.sv: 89 sites; StartWrite 34)
  - the ResourceDeposit handle and obj-into-entity-field writes (GrowableEntity TimeCachedValue)
  - BaseEntity._autosaveBuffer
  - BaseMountable.rigidBody
  - TrainCar.completeTrain
  - TrainEngine/GroundVehicle.engineController
  - ItemDefinition.stackable
- **21 emitted bodies with `todo!`.** None has a vector in these sets; see `out/emit/gen-<worktree>/gen-report.json` rows `Todos`.
- **Emitted fails (17 vectors), all bench-side:**
  - corpse save shape: BaseCorpse/PlayerCorpse `corpse.parentID`
  - crane and train clock drift
  - post-writes not modelled: `<CurrentTutorialAllowance>`, `_autosaveBuffer`, LivestockCorpse `<Genes>`
  - VendingMachine.AutoSaveSyncVars flags 1024 vs 1536

## Earlier batches (fix-emit)

## State
- Branch fix-emit, worktree /srv/agents/work/rf-emit. Design: research/emit/DESIGN.md § Committed.
- Generated: crates/rsf-server/src/emit/generated/ (traits, emitted, defaults, field_bind, proto_bind, table),
  `task emit:gen` (tools/emit-gen.sh; was emit-vectors.sh). Set = data/vectors/server fns + `/// port:` tags
  under src/emit/live/. Deterministic: two regens byte-identical. 540 fns, 519 without todo!.
- `pub mod emit` now always compiled; rsf-emit a plain dep; `--features emit` only gates harness.rs + table.
- Live wrappers: src/emit/live/deep_sea.rs (`is_inside_portal`, `init_bounds`), each `/// port:` + `#[hit]`.
- EcsCx.world is `Wa` (Mut | Ref); `EcsCx::shared(&World)`; DerefMut on Ref = `unbound` panic.
  bind/*.rs: every bare `self.world` arg is now `&self.world` / `&mut self.world` (same refs as before).

## Batch 1
- DeepSeaManager.IsInsidePortal(Vector3,PortalModeEnum): emitted; called by metabolism/weather.rs `rain`
  (entrance || exit → raw `state.rain`) and `snow` (arctic != 0 && entrance → 0). Before: no portal checks.
- DeepSeaPortal.InitBounds: emitted; called at deep_sea_portals.rs `spawn` (ServerInit), activate/deactivate
  (OnFlagsChanged), `adopt` (Load). `PortalEntrance(Vec3)` → `PortalStatics { entrance_at, entrance_bounds,
  exit_at, exit_bounds }`, same insert points (first insert: an entrance opening; exit after it).
- Binding: bind/deep_sea.rs (statics, DeepSeaPortal.PortalMode from `Portal`, OBB as `H::Obb` → rsf_physics
  `Obb::contains`); bind/entity.rs `BaseEntity.WorldSpaceBounds` → `entity::bounds::world_bounds`.
- Vectors: none capture either fn (no probe). Unit: tests/server/unit/emit_deep_sea.rs (default OBB = origin
  only; mode picks bounds). deepsea vector suites (RSF_VECTORS=DeepSea) pass; metabolism_weather passes.

## Batch 2 (580f44234)
- live/getters.rs: IOEntity.IsPowered (elevator mod/lift, computer, cctv_view, refrigeration), Elevator.get_IsTop
  (elevator mod/statics/static_load, map_post), RidableHorse.get_IsForSale (vehicle_hurt), get_HasDoubleSaddle
  (engine/horse.rs re-export), BasePlayer.GetRadius (standing, server_fall's RADIUS const gone).
- live/hooks.rs (empty base virtuals): PatrolHelicopterAI.State_Idle_Leave/State_Patrol_Leave (heli/states.rs),
  BaseNetworkable.PostInitShared (DecayEntity's base call), ResetSyncVars (Recycler's), BaseVehicleModule.
  PostConditionalRefresh (camper.rs dispatcher, before the camper override).
- Picked from the 191 bound-now fns whose vanilla callers are ported in rsf-server. Not wireable: callers in
  rsf-io/-deploy/-vehicle/-ai (no rsf-server dep), world-less sites (navbuild `skipped`, Sail flags, horse decay
  records), virtuals with unmodelled overrides (IsRootEntity, AllowOverlappingSpawns, ForceSurfaceAmount).
- Census false-unported: tags without namespace/getter prefix (`QuaternionEx.LookRotationForcedUp` vs
  `UnityEngine.QuaternionEx…`, `DecayEntity.BypassInsideDecayMultiplier` vs `get_…`). Emitted
  LookRotationForcedUp uses `look_rotation_fwd(up)` / `native::look_rotation` where rsf-unity's hand port uses
  `look_rotation(up, UP)` / `unity::look_rotation`: unverified difference, harness it before wiring either way.

## Census + Unity (9b1989dd4)
- porttags `progress::Spelled`: tags/vectors/hits count a census method when spelled without its
  namespace or by a property (`T.P` → `get_P`/`set_P`); a namespace-dropped spelling only when one census
  type has it. 525f9e5c2: 1816 → 1701 unported. `rsre emit` skips methods an rsf-unity fn ports.
- LookRotationForcedUp: emitted and rsf-unity agree (look_rotation_fwd = look_rotation(f, up())).

## Batch 3 (2a140aae1, 449a9b6d0)
- live/player.rs over bind/player.rs: TimeSinceWoundedStarted, ApplyWoundedStartTime, WoundInsteadOfDying
  (combat/wounded.rs), estimatedVelocity/Speed/Speed2D get+set (entity/estimated.rs: 2D derived, never
  stored), PlayerMetabolism.UpdateWorkbenchFlags (craft/workbench.rs; `metabolism.owner` watch field).
- 449a9b6d0: speed_2d_of through rsf-unity `magnitude_xz` (fix-monooracle: Mono's wide sum; the old f32
  formula predates batch 3). TODO(exact) at `wounded_start`'s pin fallback.
- A/B d4ab1677c vs 5cfeb1ece: 17 entries change ours.jsonl only, all `updatemetabolism` RPC floats 1 ulp
  (the magnitude_xz fix); end state equal, regress 263 PASS, reports unchanged
  (out/ab-runs/20261209-144712-1064791, explain-20261209-162758).
- fix-monooracle source compare: all 10 match vanilla. Proof for estimated: this A/B, not stepdiff runs
  on other trees; once fix-stepdiff lands, `task stepdiff -- BasePlayer.UpdateEstimatedVelocity` here.
- Next: 75 fns with rsf-server callers need only infra/entity members (out/emit/unlock/bundle-needs.json,
  scratch members.py/callers.sh): base `__nv` calls, BasePlayer backing fields, Network writes.

## Batch 4 (598faa221, pushed 75be63bfd)
- 9 fns: BasePlayer get/set_currentTimeCategory, get_hasPreviousLife, set_desyncTimeRaw, get_IsAiming;
  PoweredRemoteControlEntity.IsStatic / get_ViewerCount, CCTV_RC.get_skipMoveUpdate; RidableHorse.get_IsLeading.
- bind/rc.rs: hand T_PoweredRemoteControlEntity (Camera/Viewers; rcControls via cctv_tick::rc_controls).
  Gotcha: any `impl T_X for` in bind/ (even base_saves!) marks T_X bound, so field_bind skips all its fields.
- Targeted A/B 19 entries 0 changed (ab-needed says ALL for bind/ edits: give an explicit list).
- Stepdiff gaps: GatherPlayersToUpdate args not rebuildable; UpdateClients overload pick (fix-stepdiff3);
  estimatedSpeed2D unpaired until `trace_locals(ret = ...)`.
- Cheap 1-2-member candidates are exhausted. Next: statics (watch::Static registry + convars), then T8.

## Statics + T8
- Statics bind generically: field_bind.rs → bind/statics.rs `static_get[_or]`/`static_set` over
  `watch::Static`, else the convar whose convars.json `source` is the field. A convar static carries its
  C# default (rsre Emit/ConvarDefaults.cs, from out/truth/<build>/convars.json) for worlds whose
  ConsoleVars lacks it (unit fixtures). Live: OvergrazedArea.get_Radius / get_DurationMinutes.
- Still to bind: 52 statics with no watch::Static (TerrainMeta.*, Net.sv, NexusServer Started, …);
  WorldStatics (world/world_port.rs) is no resource, so its hand callers can't feed them yet.
- T8 `--test emit_fuzz`: mutates each emitted fn's vectors (args + pre leaves; ids/refs/quaternions
  frozen), runs hand and emitted, compares Observed. A mutant counts only when its unmutated vector runs
  on both sides and the compared part agreed there. First run found the bind/entity.rs ticksSinceStopped
  gap (read the player component only; a non-player's count is the handler's): fixed, which also
  cleared emit_vectors' one EMIT-FAIL. Most mutants skip because the emitted side is unbound.
- Binding rank (T8): (unported + TODO(exact) + hand-only-vector fns) × census; the script, tools/emit-rank.py, was deleted in a1ae8a0e4 (`git show a1ae8a0e4^:tools/emit-rank.py`)
  calls per unbound type (usage in its docstring).

## A/B
- Full byte A/B (Cargo.toml → ALL): 3fb0d505c vs ce1dbba80, 0 DIFF of 263 (out/ab-runs/20261208-172123-2566274).
  No control (main: only on unexplained movers).

## Harness (cargo test --features emit --test emit_vectors)
- 85 suites; both pass 750 (+172 via registry), hand-only 1621, emit-only 0, EMIT-FAIL 0.

## Blocked / next
- fix-queue's callees (PlayerInventory.WearItemCheck/CanWearItem, GetBackpackWithInventory): need an item
  binding over the live item model (no Item/ItemContainer handles yet), truth for ItemModWearable occupation
  (targetWearable over/under; not in out/truth items.json; npcOnly/preventsMounting are), and the wear
  accept site (item/container.rs:150) is pure data with no world. WearItemCheck emits clean (0 todo!).
- port:queue --ready's other steps are engine glue (GameObjectEx, GameManifest, FindBone): no emit value.
- DeepSeaPortal.DestroyShared's static clears: hand port `deep_sea_portals::destroy_shared` via `on_kill`
  (entity/kill.rs), gated on `Portal` so non-portals record no hit.
