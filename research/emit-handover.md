# Emit line: handover (2026-12-12)

The emitted bodies run against fix-autoprobe's `out/autoprobe/vec-er` + `vec-near` (560 fns, 2700 vectors).

## Final count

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

## Shipped

| Branch | What it does |
|---|---|
| fix-emitscale3 | Routed callees record their receiver. Adds `EMIT_EXTRA` and the per-fn emitted pass/fail/skip line. |
| fix-benchpre | Bench pre-state fixes, see below. |
| fix-emitwire | Wires the candidates in, see below. |
| fix-emitall | `ServerPort::with_emitted` now covers every table tag, not only tags that have a hand invoker. Before this, 1284 vectors of unported fns never ran their emitted body. |

fix-benchpre covers:
- non-player `Weight` and `unHostileTime`
- player `_health` and `lifestate`
- the estimatedSpeed, estimatedSpeed2D and currentTimeCategory watch fields
- `default_fields!` accepts the default value on an entity without the host
- the sleeper's ServerFall flag. This overlaps fix-vecbench's `hold_server_fall`; keep theirs, which sets the flag only.

fix-emitwire covers:
- NPCVendingMachine.get_CurrentEraRestriction, World.get_Procedural and NPC(Simple)MissionProvider.ProviderID/ProviderPosition now run their emitted bodies.
- Several hand ports renamed their params to vanilla's names so the bench can run them. `data/emit/extra-fns.txt` keeps the extra fn set across regens.

## Left, by vectors (vec-er + vec-near skips; the log lists only the top 40 reasons, so these are lower bounds)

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
- **21 emitted bodies with `todo!`.** None has a vector in these sets; see `out/emit/gen-report.json` rows `Todos`.
- **Emitted fails (17 vectors), all bench-side:**
  - corpse save shape: BaseCorpse/PlayerCorpse `corpse.parentID`
  - crane and train clock drift
  - post-writes not modelled: `<CurrentTutorialAllowance>`, `_autosaveBuffer`, LivestockCorpse `<Genes>`
  - VendingMachine.AutoSaveSyncVars flags 1024 vs 1536
