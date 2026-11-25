# Core-type ports (rsf-server)

Core types port into rsf-server itself (decision 2026-11-21): new files only, `pub fn` + `/// port:` +
`#[crate::probe::hit]`, unwired; every tag gets a `Vector-Skip` trailer. The per-agent files of rounds
4–6 were folded here on 2026-11-24 (`git log -- research/core/` has them); their open items are below.
Live parts: research/core/snapshot-order.md (fix-snap-order), research/net-handover.md (fix-dismount),
research/core-bench-handover.md (bench claims).

## Passes (branch: scope → result)

- fix-port-player: BasePlayer (+nested), PlayerInventory/Eyes/Loot/Metabolism/Modifiers/Belt → entity/player_*.rs.
- fix-port-entity: BaseEntity, BaseNetworkable, BaseCombatEntity, BaseMountable, Trigger* → entity/*_port.rs.
- fix-port-items: Item, ItemContainer, ItemManager, ItemMod*, loot → the arena `item/graph/` (`ItemGraph`).
- fix-port-world: Climate, ConVar.Weather, World, HeldEntity, BuildingBlock, BaseProjectile → world/, rsf-farm.
- fix-port-core3: visibility grid, occlusion, ConnectionQueue, WaterLevel, ServerMgr, clans → *_port.rs.
- fix-core5: census `(none)` methods (vehicles 221, deploy ~410, world 282, games 299 fns) + rsf-unity math.
- fix-core-exact: wired `(none)` ports at their live call sites, (none) verified 940 → ~967.
- fix-core-vec: `core-*` scenario vectors, StartSetFlags wiring, (none) verified 972 → 1029.
- fix-bench-gaps: bench claims, `block::set_flag` removed (starts via `base::flags::set`, stops via
  `block::stop_flag`), bench 1741 → 1749 pass.

## Open

Wiring and behaviour (each a byte A/B):
- Still nohit: IsDebugging, TriggeredNoclip + HasMovedInLS/ComparePos (TriggerParent lacks the
  EntityMovementMask check), BaseScriptableObject ops, ByteMap, get_IsNpc, IsBot (occlusion::supports takes
  `&Player`), GetNetworkPosition/Rotation (save takes `&Transform`), TerrainWaterMap.GetHeight01 (ours' lerp is
  f32, the port uses `lerp_exact`).
- TriggerParent sleep gate: needs a per-trigger LastTriggerWorldPos and the trigger GameObject's own
  `transform.position` from truth; the box-centre / per-contact draft was dropped.
- SetHealth → OnHealthChanged (13 overrides to check for base calls); GetMaxSpeed → EvaluateSwimming.
- A puppet animal's later snapshots to other connections go ordered where vanilla's are cached
  (sja2-firespread-s35 cow, 5.9 s; same on master).
- Live item code runs the owned tree in `item::*`; moving it onto `ItemGraph` is a project of its own.

Vectors and captures:
- 72 skip-only core tags (not in data/): no invoker (`&self`/`Option<&T>` returns, setters) or pre fields the
  bench can't set (`primaryMagazine.capacity`, `PlayerEyes.bodyRotation`, stall timers).
- Load gaps: basePlayer.heldEntity, SleepingBag favourite/compass, IsBuildingBlockedBy*, gestures,
  radiationLevel.
- clocks3-loot-s30 uid 32037 closes (flags 256/128 at 17.36) are stream-inferred and suspect: recapture with
  the invoke probes.
- `BaseEntity.ResetState` (`entity/networkable_port.rs`): claim once parentEntity, ResetSyncVars and
  _spawnable are filled.
- AnimationCurve.Evaluate (rsf-ai root_motion, deep_sea_sync): blocked on per-prefab keyframes and wrap modes
  from the asset dump, then the native evaluator against oracle rows.

Duplicates to merge or tag in the exact pass (don't re-port):
- Flags: `base::flags::set_local` vs `flags_port::set_flag_local` (adds InvalidateNetworkCache and recursion).
- MaxHealth: `privilege::decay::max_health` ignores `_maxHealth`/override; `combat::health_port::max_health` reads them.
- BaseMountable.GetMounted/Save/IsSeatClipping = `vehicle::mount::{mounted_on,save}`, `vehicle::clipping::clipping`.
- GetLocalVelocityServer = `deployable::sam::velocity::local_velocity_server`; TerrainMeta.OutOfMargin inline in
  `entity::valid_bounds::inside`; ServerMgr.OnEnterVisibility inline in `entity::groups`.
- Player: AntiHackPadding, WorldSpaceBounds (entity/bounds.rs), OnHealthChanged (combat/state.rs), PlayerLoot.Check
  (loot/panel.rs), metabolism/modifiers ServerUpdate, ServerEnforceViolations (rsf-antihack validate.rs), and the
  PlayerServerStates frame loop (ours' schedule).
- World: Climate.StartRainGraceCheck = metabolism/rain_grace.rs; BuildingBlock.ShouldUseCastNoClipChecks =
  entity/cast_noclip.rs; rsf-io `climate::Fields` duplicates rsf-farm `WeatherPreset`.
- Items: RemoveFractionOfContainer, StorageContainer.Save, CycleCooking, FoodSpoiling, ArmorSlot counts exist inline.
- Live, untagged: NetworkVisibilityGrid.Layer.PositionToGrid/GridToPosition (entity/visibility.rs), GlobalNetworkHandler
  (entity/global.rs, cadence only), `visibility::global_network_group` = BaseNetworkable.GetGlobalNetworkGroup.

Ledger cleanup:
- entity/map_spawn.rs:97 prose "ServerMgr's" resolves type-wide (all 57 ServerMgr methods read as ported).
- ~480 unresolved tags (spaced or C#-keyword hints, ambiguous overloads); entity/visibility.rs:175 AddGroups and
  privilege/outside.rs (`BaseEntity.IsOutside`, no overload hint) have bad hints.
- Untaggable: AStarNodeComparer's explicit `IComparer<AStarNode>.Compare`, JunkPile coroutine `get_Current`.

Not reached by breadth: Blackjack round flow, Pooltable spline/mountable, Drone.FixedUpdate, RecyclerConfig,
ShopFront, PagerEntity, MiningQuarry, CargoShipContainer, ~30 one-method deploy types, LootSpawn,
EnvironmentVolume*, BaseMission.PositionGenerator, ItemModProjectileMod subclasses, SetHostileDuration
(`UnHostile`'s map is private to combat/state.rs).

Not ported (engine or unmodelled state): BasePlayer tick/parallel pipeline and live-state accessors, BaseNetworkable
save/stream/sync-var/occlusion families, TriggerParent jobs, GamePhysics NativeArray batches, ServerOcclusion jobs,
WaterLevel jobs and volumes, ForceUpdateTriggers (needs collider → trigger-entity mapping), DeepSeaManager portal
bounds, BaseProjectile mod/recoil assets, RelationshipManager mugshots, ScriptableRef (ours stores data, not refs).

## Gotchas

- Never probe `BaseNetworkable.get_PrefabName` under a prefab `when`: the filter calls it, infinite recursion.
- This build has no `BaseEntity.SetFlag`: scenarios use `SetFlagLocal`. After `Die` a player tag is null: use
  `rsf.set pl lifestate Dead`.
- BasePlayer.* is a `[closure] shared` glob: `task port:queue -- BasePlayer` errors; queue each census name.
- Trailer names have no parameter list; overload hints spell generics without arity (`List`), arrays as `BasePlayer[]`.
- Flag constants come from the decompile (ItemDefinition.Flag.Backpack = 8, BaseEntity Reserved1/2/3 =
  0x80/0x100/0x200, Reserved6 = 0x4000, Disabled = 0x40, Open = 8).
- Vanilla null-derefs stay TODOs, not panics. Realtime sites use SimTime (TODO(exact)).
- Remote build adds `--message-format`: don't pass your own.
