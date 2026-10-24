# Combat (M4)

`crates/rsf-server/src/combat/`. Vanilla citations: build 26139947
(`out/decomp/26139947/src/Assembly-CSharp/`): BaseCombatEntity.cs, BasePlayer.cs (OnAttacked,
Hurt, ScaleDamage, Die, OnDied, wounding 16368-16700), HitInfo.cs, ProtectionProperties.cs,
ItemModWearable.cs, DamageProperties.cs, SkeletonProperties.cs, DirectionProperties.cs,
BuildingBlock.cs, DecayEntity.cs, LootableCorpse.cs, PlayerCorpse.cs, ConVar/Global.cs (respawn).

## Damage

### Data

| Piece | Source |
|---|---|
| `ProtectionProperties` (armor, grades, `baseProtection`) | truth protection.json (`truth::Protections`) |
| `ItemModWearable.protectionProperties` / `armorProperties` | truth items.json (`ItemDefinition.wear_protection` / `wear_armor`) |
| `BuildingGrade.damageProtecton` | truth building.json (`GradeAsset.damage_protection`) |
| `BaseCombatEntity` fields: `baseProtection`, `skeletonProperties`, `sendsHitNotification`, `sendsMeleeHitNotification`, `markAttackerHostile`, `BaseMelee.damageProperties`, `DecayEntity.debrisPrefab` | truth entities.json (`truth::fields::CombatFields`) |
| `SkeletonProperties` bones, `ArmorProperties.area`, `DamageProperties`, per construction `DirectionProperties` / `WeakpointProperties` | `rsf.combat` (`config::DEFAULT_COMBAT` = `out/combat/26139947/combat.json`): `placebake --bundles <install>/Bundles --building <truth>/building.json --out <scratch> --combat-out FILE` reads them from the server bundles; `combat::data::CombatData` |

`combat.json`: `skeletons[] {name, bones[] {bone (GameObject name), boneName, area}}`, `armor[]
{name, area}`, `damageProperties[] {name, fallback, bones[] {area, damage}}`, `prefabs[] {path,
prefabID, directions[] {pos, rot, center, extents, extraProtection}, weakpoints[] {pos, rot,
blockWhenRoofAttached}}` (poses root-space). Bone keys are `StringPool.Get(GameObject name)`, as
`SkeletonProperties.BuildDictionary`. A missing default file warns and leaves every hit without a
bone area (no headshots, no area armor). 26139947: Skeleton.Player 83 bones, Damage.Default head
×2 / legs and feet ×0.75 (Damage.Melee falls back to it), 79 constructions with
DirectionProperties (all `BuildingShell`). Tests use a hand-copied subset
(`tests::damage_fixture`); `tests::damage::the_baked_player_skeleton…` (ignored) checks it
against the bake.

### Hit bones (API for the projectile path)

Vanilla's server has **no hitbox geometry**: `HitboxSystem.PreProcess` strips every
`HitboxDefinition` serverside and the server's player prefab has no skeleton (rsf-assets-scan
`--prefab assets/prefabs/player/player.prefab`: root components only). The client reports
`Attack.hitBone`; the server maps it to a `HitArea` and rejects a player hit whose bone has none.
So there is no "position → bone" lookup to port; the projectile code uses:

```rust
use crate::combat::skeleton::{area, bone_area, is_headshot, skeleton_lookup, find_bone};
bone_area(world, &info)            // HitInfo.boneArea: area::NONE (-1) unless a known bone
skeleton_lookup(world, entity, b)  // BaseCombatEntity.SkeletonLookup
is_headshot(world, &info)          // HitInfo.isHeadshot
find_bone(world, entity, b)        // SkeletonProperties.FindBone → (boneName, area)
```

`BasePlayer.OnProjectileAttack`'s "Bone is invalid" check is `hit entity is a player &&
bone_area(world, &info) == area::NONE` (melee does the same, `melee::check`). A validated hit goes
to `crate::melee::on_attacked(world, target, &mut info)` (the `HitEntity.OnAttacked` dispatch:
resources, players, combat entities, then `melee::on_died` for a death); fill `HitInfo` with
`initiator`, `weapon` (its prefab is `WeaponPrefab`: `BaseProjectile` → wound unless headshot),
`source` (the attacker's userid = `Predicted`), `hit_bone`, `point_start/end`, positions,
`damage_types`. `HitInfo.damageProperties` is read from the weapon prefab's `damageProperties`
field (BaseMelee's; set the projectile's when it differs — TODO for W2: `Projectile.damageProperties`).

### Flow

- `BaseCombatEntity.OnAttacked` → `DoHitNotify` (once a frame, not for a headshot on a player,
  melee only with `sendsMeleeHitNotification`) → `Hurt` (`hurt::base_hurt`): `ScaleDamage`, the
  DirectionProperties (when `PointStart` is set: each `extraProtection` applies unless
  `IsWeakspot` — the hit from behind the attribute (> 100°) inside its OBB, a weak point visible
  from the attacker's eyes, roof rule), the `server.*damage` scales, Fun_Water 0 for non-players,
  health, `lastDamage`/`lastAttacker`, the attacker's `MarkHostileFor(60)` (players:
  `SetHostileLength` to them) when the target has `markAttackerHostile`, `SetJustAttacked`
  (`Client_SetJustAttacked` to the group), then `Die`.
- Non-players (`structure::hurt`): `BuildingBlock.Hurt` (under `server.pve` the attacking player
  takes it), `ScaleDamage` = the grade's `damageProtecton` for a block, else `baseProtection`.
  Death: `melee::on_died` — loot drops, `DecayEntity.OnDied` debris (`debrisPrefab` at the block,
  removed after `server.debrisdespawn` 30 s), `Kill(Gib)`; stability collapse and the building
  split follow from the `Links` / `Decay` removal hooks.
- Players (`player`): `BasePlayer.OnAttacked` — each worn item protecting the hit area loses
  `Σ clamp(raw damage × protection, 0, condition)`; the base OnAttacked; bleeding `+ total × 0.2`
  for a bleed-causing hit; `CheckDeathCondition`; `TakeDamageHit`; flinch signal and the headshot
  effect. `BasePlayer.Hurt`: immortal right after being downed (0.25 s), `pending_health`, base
  Hurt with `BasePlayer.ScaleDamage` (the hit area's armor `Σ protection × (broken ? 0.25 : 1)`,
  else the clothing base protection: a sixth, AntiVehicle 1; then `DamageProperties` by area),
  `UpdateMetabolism`, `DirectionalDamage(pointStart, majority, ceil(total))`.
- `BasePlayer.Die`: the active item drops at the eyes, then `EligibleForWounding` (melee always,
  a gun unless headshot, else fall/bite/bleeding/hunger/thirst/poison; not asleep, not within
  `rewounddelay` 60 s) → crawling (health `Random.Range(int 7, int 12)`, 40–50 s) or
  incapacitated (fall: 2–6 hp, 10–25 s), `CLIENT_GetWoundedInformation`; `WoundingTick` each
  second, then the recovery roll (0.2 + food bonus 0.075; incapacitated 0.1) or death.
- `BasePlayer.OnDied`: `PlayerCorpse` (player_corpse.prefab at the centre, `eyes.bodyRotation`;
  main, wear, belt move into three new containers; `storageBox` = the wear container; removed
  after `server.corpsedespawn` 300 s), `Strip`, the `echo You died: …` line, the dead snapshot,
  the life story's end (death info: attacker, distance, weapon, bone), `OnRespawnInformation`
  with the previous life, RPC `OnDied`. A crawler that dies gets 2–6 health back from
  `StopWounded` (vanilla does too).
- Respawn: console `respawn` (`global.respawn`, 5 s cooldown) → `Respawn` → `RespawnAt`
  (`combat::respawn::on_respawn_at` clears the wound state, resets the metabolism, starts the
  life story).
- Metabolism (`metabolism`): only bleeding and `pending_health` are simulated; every
  `metabolismtick` (1 s) the bleeding drains as Bleeding damage; `UpdateMetabolism` sends a full
  save when dirty, else the changed fields. Players never hurt have no metabolism component (no
  traffic change for existing sessions).

### Tests (`tests::damage`, `tests::damage_structure`)

Rock (10 Blunt) on a 55 hp player: body 10, head 20, knee 7.5; an unknown bone rejected; wood
helmet + jacket: head 10 × 0.75 × 2 = 15, stomach 10 × 0.6 = 6, condition −2.5 / −4; lethal hit →
crawling (7–11 hp) with the rock dropped, a head hit kills, the corpse holds jacket and torch,
`respawn` restores 55 hp and the default items; a downed player recovers or dies after 40–50 s;
a twig wall takes 2 a hit (BlockTwig Blunt 0.8), the twig foundation shot to 0 gibs and its wall
collapses.

### Not ported

Corpse looting (`RPC_LootCorpse`: the loot panel holds one container) and the corpse's despawn
backpack (`LootableCorpse.DropItems` → item_drop_backpack), `DropBackpackOnDeath`, corpse/drop
physics (they stay where spawned), `RandomUsernames` (`streamerName` ""), the broken-headgear
drop, armor slots, safe zones, PvE, god mode, game modes, modifiers, water guns, bee stings,
wallpaper, `LifeStoryShotHit` weapon stats, medkit revival, sleeping-bag respawn options, the
full metabolism (calories, hydration, temperature), the combat convars are constants
(`combat::convars`), vanilla's cached clothing base protection (computed per hit here).

### What a vanilla PvP oracle session must contain

Two players on local vanilla 26139947 (the second account: a real or headless client), recorded
with `tools/tap` on both connections, `server.corpsedespawn` default:

1. Rock hits from A on B: one each on torso (spine), head and a leg, ≥ 1.3 s apart — health,
   `TakeDamageHit`, `DirectionalDamage`, `HitNotify`, `SetHostileLength`, flinch signals, the
   headshot effect, `UpdateMetabolism` (bleeding from a bow/spear/salvaged sword hit too).
2. B wearing wood helmet and wood jacket (or roadsign/metal facemask), the same hits — health and
   the `UpdatedItemContainer` condition loss.
3. Hits until B is downed (crawling: `CLIENT_GetWoundedInformation`, the dropped active item,
   the Wounded/crawling snapshot), then: (a) one more hit kills; (b) in a second life, left to
   bleed out / recover past 50 s.
4. B's death screen: `OnDied`, `OnRespawnInformation` (previous life), the corpse spawn and its
   snapshot, then B's `respawn` console command and the new life's join traffic; A walking
   up to the corpse and opening it (RPC_LootCorpse, for the loot-panel port).
5. A gun kill (W2): a headshot (no wounding) and a body shot.
6. Structures: a twig and a wood wall hit from both sides (DirectionProperties soft side),
   destroyed (gibs, debris, collapse of what it supported, `SetHostileLength`).
