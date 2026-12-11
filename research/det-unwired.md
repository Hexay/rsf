# Det: ported methods vanilla calls that ours never reaches (2026-12-11)

Question: in a det recording, which `/// port:` methods does vanilla call that ours' run of the same entry never
reaches? A port vanilla runs but ours never enters is unwired: ours does that work inline elsewhere, or not at all.

Method and regeneration: `tools/det-unwired.py` (its docstring). The inputs were two quiet-tier recordings that were
held, not pinned on master: det-q-items (`out/det/items/a/q-items`) and det-q-combat (`out/det/combat/a/q-combat`).
Their census replays are in `out/det/census/<name>/`, and ours' runs in `out/det/repin-{items,combat}`.

## Counts

| recording | instrumented ported methods vanilla calls | ours misses | reached by no det run | only in this recording |
|---|---:|---:|---:|---:|
| det-q-items | 1946 | 1180 | 1103 | 93 |
| det-q-combat | 1894 | 1181 | 1083 | 85 |

## Reading: read the net-id drift first

Most of the misses are not unwired ports. Ours parts from vanilla at frame 4: the spawn-group spawns differ from f32
on, and net ids drift (the bot is 5585 in vanilla, 5830 in ours). The bot's recorded inputs then name vanilla's
entities, so ours drops them. In ours' runs of these two entries, ours never handles `PlayerInventory.ItemCmd` (the
drops) or `BaseMelee.PlayerAttack` (the swings), although the bot sent both and other det entries reach them. So the
scenario-driven rows below say "ours never got the input", not "ours has the port unwired". Re-run the tool once the
boot-time differences (net ids) are pinned: fix-seabrain and fix-lsnav, per the census re-baseline.

The boot and shared misses (about 1090 per recording, the same set in both) are a separate, longer list. Top by
vanilla calls: `ByteMap.get_Item` (11.0M), `TerrainPlacementMap.GetBlocked` (9.7M over two tags), `ByteMap.get_Size`,
`ByteMap.set_Item`, `ServerOcclusion.GetGridIndex` (2.6M), `WorldPositionGenerator.SlopeCheck`,
`TerrainHeightMap.GetSlope`, `SpawnHandler.FindAll`. These run at boot and spawn fill in vanilla. Ours loads its
world through pinned boot state, so these tags stay cold in every det run. They are the candidates for "the work is
done inline elsewhere", and each needs a look at where ours samples the terrain and placement maps.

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
| 10 | `DroppedItem.OnDroppedOn` | `crates/rsf-server/src/item_physics/merge.rs:29` | no |
| 6 | `Item.CreateWorldObject` | `crates/rsf-server/src/weapons/world_object.rs:48` | no |
| 5 | `BasePlayer.GetDropPosition` | `crates/rsf-server/src/entity/rpc_item_cmd.rs:112` | no |
| 4 | `PlayerInventory.ItemCmd` | `crates/rsf-server/src/entity/rpc_item_cmd.rs:16` | no |

det-q-combat:

| calls | method | port tag | another det run reaches it |
|---:|---|---|---|
| 20 | `BaseEntity.GetParentVelocity` | `crates/rsf-server/src/deployable/sam/velocity.rs:47` | no |
| 14 | `BaseEntity.AntiHackVelocity` | `crates/rsf-server/src/entity/bounds.rs:242` | no |
| 9 | `Rust.DamageTypeList.Set` / `.Get` | `crates/rsf-server/src/combat/hit_info_port.rs:13`, `:7` | no |
| 9 | `HeldEntity.get_UsingInfiniteAmmoCheat` | `crates/rsf-server/src/guns/fire.rs:30` | no |
| 9 | `BasePlayer.GetInfoBool` | `crates/rsf-server/src/entity/player_lookup.rs:62` | no |
| 7 | `Projectile.WaterMaterialID` | `crates/rsf-server/src/combat/effect_init_port.rs:87` | no |
| 7 | `BasePlayer.MarkHostileFor` / `IsHostilePaused` | `crates/rsf-server/src/combat/state.rs:156`, `entity/player_state.rs:51` | no |
| 5 | `HitInfo.PositionOnRay` | `crates/rsf-server/src/combat/hit.rs:141` | no |
| 5 | `GamePhysics.OverlapSphereHasEntity` | `crates/rsf-server/src/melee/check.rs:193` | no |
| 5 | `Effect.server.HandleWeaponEffects` / `CanPlayImpactEffect` | `crates/rsf-server/src/combat/effect_init_port.rs:108`, `:93` | no |

## Caveats

- Coverage counts only rsf-server `#[hit]`/`#[port]` fns. Tags in other crates (rsf-physics, rsf-ai, rsf-farm) and
  const fns are left out of every count above.
- Vanilla census counting starts at `ServerMgr.Initialize`, and callers JIT-compiled before patching keep inlined
  copies of small callees, so a few vanilla calls are missed (tools/rsre/README.md § census).
- Shared fns give false coverage hits: a name ours reaches may stand for a different call site.
