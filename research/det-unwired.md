# Det: ported methods vanilla calls that ours never reaches (2026-12-11)

Question: in a det recording, which `/// port:` methods does vanilla call that ours' run of the same entry never
reaches? A port vanilla runs but ours never enters is unwired: ours does that work inline elsewhere, or not at all.

Method and regeneration: `tools/det-unwired.py` (its docstring). The inputs were two quiet-tier recordings that were
held, not pinned on master: det-q-items (`out/det/items/a/q-items`) and det-q-combat (`out/det/combat/a/q-combat`).
Their census replays are in `out/det/census/<name>/`, and ours' runs in `out/det/repin-{items,combat}`.

## Counts

Ours' runs map the bot's input ids (fix-detinputids, docs/net/replay/DET.md); "reached by no det run" still reads
the other entries' stores from before that change.

| recording | instrumented ported methods vanilla calls | ours misses | reached by no det run | only in this recording |
|---|---:|---:|---:|---:|
| det-q-items | 1946 | 1117 | 1070 | 73 |
| det-q-combat | 1894 | 1096 | 1033 | 38 |

Before the input id map, the counts were 1180/93 for items and 1181/85 for combat. Ours had dropped the bot's input:
it named vanilla's net ids (the bot is 5585 in vanilla, 5807 in ours). With the map in place, ours reaches
`PlayerInventory.ItemCmd`/`MoveItem` (items), `BaseMelee.PlayerAttack`, `BaseProjectile.CLProject`/`Reload` and
`BasePlayer.OnProjectileAttack` (combat). Combat gained 124 hits and items gained 95.

## Boot and shared misses

These are about 1050 per recording, the same set in both. Top by vanilla calls: `ByteMap.get_Item` (11.0M),
`TerrainPlacementMap.GetBlocked` (9.7M over two tags), `ByteMap.get_Size`, `ByteMap.set_Item`,
`ServerOcclusion.GetGridIndex` (2.6M), `WorldPositionGenerator.SlopeCheck`, `TerrainHeightMap.GetSlope` and
`SpawnHandler.FindAll`. These run at boot and spawn fill in vanilla. Ours loads its world through pinned boot state,
so these tags stay cold in every det run. They are the candidates for "the work is done inline elsewhere".

## Scenario-only misses, top by vanilla calls

det-q-items:

| calls | method | port tag | another det run reaches it |
|---:|---|---|---|
| 142 | `DroppedItem.GetNetworkTime` | `crates/rsf-server/src/item_physics/dropped_item.rs:93` | no |
| 42 | `Item.get_despawnMultiplier` | `crates/rsf-server/src/truth/rarity.rs:14` | no |
| 16 | `Item.GetWorldModel` | `crates/rsf-server/src/item/graph/item_flags.rs:147` | no |
| 16 | `DroppedItem.GetDespawnDuration` | `crates/rsf-server/src/item_physics/dropped_item.rs:111` | no |
| 13 | `StorageContainer.ShouldRequireAuthIfNoCodelock` | `crates/rsf-server/src/loot/storage_container.rs:234` | no |
| 13 | `BaseEntity.CanBeLooted` | `crates/rsf-server/src/entity/state_port.rs:75` | no |
| 6 | `Item.CreateWorldObject` | `crates/rsf-server/src/weapons/world_object.rs:48` | no |
| 6 | `DroppedItem.OnParentChanging` / `DoServerDestroy` | `crates/rsf-server/src/item_physics/dropped_item.rs:250`, `dropped_item_pose.rs:43` | no |
| 6 | `BaseMission.RemovePositionBlockers` / `MissionInstance.Reset` | `crates/rsf-server/src/notify/mission_instance_port.rs:181`, `:138` | no |
| 5 | `BasePlayer.GetInheritedDropVelocity` | `crates/rsf-server/src/entity/player_held.rs:81` | no |

det-q-combat:

| calls | method | port tag | another det run reaches it |
|---:|---|---|---|
| 20 | `BaseEntity.GetParentVelocity` | `crates/rsf-server/src/deployable/sam/velocity.rs:47` | no |
| 9 | `Rust.DamageTypeList.Set` / `.Get` | `crates/rsf-server/src/combat/hit_info_port.rs:13`, `:7` | no |
| 9 | `HeldEntity.get_UsingInfiniteAmmoCheat` | `crates/rsf-server/src/guns/fire.rs:30` | no |
| 9 | `BasePlayer.GetInfoBool` | `crates/rsf-server/src/entity/player_lookup.rs:62` | no |
| 7 | `Projectile.WaterMaterialID` | `crates/rsf-server/src/combat/effect_init_port.rs:87` | no |
| 7 | `BasePlayer.MarkHostileFor` / `IsHostilePaused` | `crates/rsf-server/src/combat/state.rs:156`, `entity/player_state.rs:51` | no |
| 5 | `UnityEngine.RayEx.ClosestPoint` | `crates/rsf-server/src/entity/ext_port.rs:70` | no |
| 5 | `Effect.server.HandleWeaponEffects` / `CanPlayImpactEffect` | `crates/rsf-server/src/combat/effect_init_port.rs:108`, `:93` | no |
| 4 | `BaseProjectile.GetProjectileVelocityScale` | `crates/rsf-server/src/guns/projectile_port.rs:103` | no |
| 4 | `BasePlayer.GetMountVelocity` | `crates/rsf-server/src/entity/player_held.rs:66` | no |

Each of these rows is a real candidate now: ours ran the same action and took another path.

## Caveats

- Coverage counts only rsf-server `#[hit]`/`#[port]` fns. Tags in other crates (rsf-physics, rsf-ai, rsf-farm) and
  const fns are left out of every count above.
- Vanilla census counting starts at `ServerMgr.Initialize`, and callers JIT-compiled before patching keep inlined
  copies of small callees, so a few vanilla calls are missed (tools/rsre/README.md § census).
- Shared fns give false coverage hits: a name ours reaches may stand for a different call site.
- Ours' state still parts from frame 4 (spawn fill), so a miss can also mean ours' world differs where the action
  landed, for example a dropped item merging differently.
