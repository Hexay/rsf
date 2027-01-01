# Combat (M4)

`crates/rsf-server/src/combat/`. Vanilla citations: build 26139947
(`out/decomp/26139947/src/Assembly-CSharp/`): BaseCombatEntity.cs, BasePlayer.cs (OnAttacked,
Hurt, ScaleDamage, Die, OnDied, wounding 16368-16700), HitInfo.cs, ProtectionProperties.cs,
ItemModWearable.cs, DamageProperties.cs, SkeletonProperties.cs, DirectionProperties.cs,
BuildingBlock.cs, DecayEntity.cs, LootableCorpse.cs, PlayerCorpse.cs, ConVar/Global.cs (respawn).

Parts:
- docs/server/COMBAT-DAMAGE.md — hurt/death flow, wounding, respawn, life stories, fall damage,
  melee on players, damage tests, not ported, replay gotchas.
- docs/server/COMBAT-GUNS.md — guns and projectiles, bows and throwables.
- docs/server/COMBAT-FIRE.md — fireballs, flamethrower, chainsaw, jackhammer.
- docs/server/COMBAT-RECORDINGS.md — what the vanilla PvP/weapon captures must contain.
- This file: damage data (§ Data, § Hit bones), § Explosives, § Corpses.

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
field (BaseMelee's; a projectile hit: the projectile prefab's, COMBAT-GUNS.md § Bows and throwables).

The hurt/death flow itself: docs/server/COMBAT-DAMAGE.md.

## Explosives (`weapons/explosive`, `thrown`, `launcher`, `flight`, M5 W2)

Vanilla: ThrownWeapon.cs, TimedExplosive.cs, DudTimedExplosive.cs, RFTimedExplosive.cs,
DamageUtil.cs, ServerProjectile.cs, BaseLauncher.cs, AimConeUtil.cs, Vis.cs.

- Data: entities.json `TimedExplosive` / `DudTimedExplosive` / `ThrownWeapon` fields
  (`truth::weapon`); `out/combat/26139947/explosives.json` (`placebake --bundles … --entities
  <truth>/entities.json --weapons-out FILE`, loaded beside `rsf.combat`): per TimedExplosive
  prefab its root `ServerProjectile` (rocket_basic: speed 18, gravity × 0.25), `Rigidbody` (the
  charges: mass 0.2, no drag) and colliders. A missing file flies everything as a 5 cm ball.
- `DoThrow` (eye, dir, scale 0..1, throw id): checks (`HasItemAmount`, cooldown, finite,
  ValidateEyePos), the `prefabToThrow` at the eyes facing `-dir`, velocity `dir × maxThrowVelocity
  × scale + estimatedVelocity × 0.5`, `Client_ThrowResult(id, netid, pos, vel, angvel)` before
  `Spawn` for a predicted throw, `StartAttackCooldown(repeatDelay)`, `UseItemAmount(1)` (spent:
  `Client_OnPreDestroyViaItemSpent`, the held entity killed). `DoDrop`: a 5 cm sphere 1.5 m ahead
  meeting a `StabilityEntity` sticks an explosive there (`onlyDamageParent` on), else it drops.
  `estimatedVelocity`: every tick, unmoved ones included, enters the tick path and finalizes
  (`UpdatePositionFromTick`/`UpdateRotationFromTick` set `TickNeedsFinalizing`), so a player
  standing still has 0.
- `ServerInit`: `SetFuse(Random.Range(min, max))` (a dud ×0.334 at 15 %, ×3 at 15 % of the rest),
  Reserved2; a dud lights its wick (On). Fuses run in `weapons::frame` (Inbound, after
  `combat_tick`).
- Flight (`flight`, each 1/16 s): a rocket is `ServerProjectile.DoMovement` (gravity, cast along
  the new velocity on mask 1237003025, move along the old facing, `ProcessHit` → hit normal →
  `Explode`). A thrown charge is a swept sphere under gravity (PhysX damping) on that mask
  without layer 20 [inferred]; on contact `OnCollision`: `DoStick` onto an entity
  (`CanStickTo`: a dud only while burning), bounce effect; unstuck it stops (on a floor) or drops
  (off a wall) — a stand-in for PhysX until W4. A cassette recorder sweeps its own box too
  (`box_sweep`): its first contact is final, ground included. A sweep misses a shape it starts in: on its first
  step a body inside entity colliders (thrown from inside a Bradley turret) gets one contact per
  collider its sphere overlaps (`start_contacts`; at its position, facing back: PhysX's per-shape
  depenetration point, normal and report order are TODO(exact); with `+rsf.physx 1` PhysX's own
  reports match vanilla's two r30 stick points). Every contact of the step that sticks it calls
  `OnCollision` (`stick::on_contact`: `Object.Destroy` waits for the frame's end, so vanilla's C4
  sticks once per overlapped shape). Each step of a free body is
  `NetworkPositionTick` → `TransformChanged`: `EntityPosition` and `Client_BodyVelocity(linear,
  angular)` to the predicted thrower, and after it stops six more (`ticksSinceStopped`).
- `DoStick`: parented with the `closest` bone, facing the surface normal, `SetJustAttacked`, the
  stick effect (broadcast); `SetMotionEnabled(false)` destroys the Rigidbody (no body velocity
  while stuck). A parent that dies (`DoServerDestroy` → children's `OnParentRemoved`) `UnStick`s
  it: unparented in place, `SetMotionEnabled(true)` adds a fresh Rigidbody that is the
  `predictedBody` again, so it falls from rest under our gravity, sending as above.
- Replays: PhysX's contact response (bounce, box tumble, where it settles) is not ported. Pins
  `bodies` (tools/replay `bodies.rs` → `weapons::body_pins`) record each fall vanilla sent after
  an unstick from its first non-free-fall step to its standstill; at the step after vanilla's
  last free-fall step (±½ step), or else at our first contact, the matching pin (prefab, last
  free-fall step within 0.5 s / 0.5 m) plays those steps, shifted by
  our position minus vanilla's, so the explosion lands where vanilla's did. `thrown_bodies` do the
  same for a thrown explosive the tap tracked (`Client_BodyVelocity`) from its first contact to
  rest, matched by place (last free-fall pose within 5 cm, 0.5 s), with its contact's bounce
  effect; a throw nobody predicted, one that sticks or explodes on contact keeps the stand-in.
  Ticks sharing a `fixedTime` are one step. Open: W4, the real contact response (rsf-physx runs
  PhysX 4.1.2 for dropped items already). `fixed_grid`: vanilla
  steps every body on one `FixedUpdate` grid (the explosives' `EntityPosition.time` is
  `fixedTime`); the nearest recorded body's phase places a new or unstuck body's first step.
  Gotcha: the grid moves over a life (the game clock falls behind in hitches) — one phase per body.
  `game_lag`: a lasting rise of a body's send-minus-`fixedTime` is game time vanilla lost in a
  hitch; when the pins' clock passes it every body's next step moves later by it (`apply_lag`).
  Bodies: rockets (ammo/), mortar shells, cannonballs, thrown charges.
  Open: the stick point is ~0.1 m off — vanilla's is PhysX's contact point of the C4's box
  collider, ours the swept sphere's; that is why a pinned fall can take over before our contact.
- Deadlines: `weapons::NextDue` (fuses, body steps, fireball `Think`s) feeds `Sim::next_deadline`,
  so they run on their own time, not the next packet's.
- `FlameExplosive` (`explosive::flame`: fire rockets, incendiary boulders, molotovs, napalm):
  before the base `Explode`, `numToCreate` `createOnExplode` fireballs at the explosive, each off
  an aim cone of `spreadAngle × spreadCurve(i/n)` around the impact normal (else up with
  `forceUpForExplosion`, else backwards) at `Range(min, max) × velocityCurve(i/n × Range(1,
  1.1))`, draws on `FlameExplosive.FlameExplode`. Deviation: `SetDelayedVelocity` applies 0.1 s
  after the spawn, ours at once; underwater = below the resting ocean. Unchecked against a
  recording. Fireballs themselves: docs/server/COMBAT-FIRE.md.
- `Explode`: own collider off, the explosion effect broadcast to the global group (local or world
  offset, normal: forward/orientation/up, the hit normal for rockets), damage around its bounds
  centre, `Kill(Gib)`. `onlyDamageParent` (satchel, C4): `RadiusDamage` on 166144 (Deployed, AI,
  Vehicle World, Player Server; the combat parent spared), then — unless stuck to a building
  block — the closest live visible block takes `1 − clamp01((d − min)/(r − min))` of the damage
  (`Hurt`), and the combat parent the full damage (`Hurt`, no point: no DirectionProperties).
  Else `RadiusDamage` on 1210222849 (rockets, beancans). `RadiusDamage` (`weapons::radius_damage`):
  `Vis.Entities` (by net id), falloff from the closest bounds point, `IsVisible(pos)`, players
  `playerDamage`, `OnAttacked` after collecting. Explosion damage is no cause for wounding
  (EligibleForWounding).
- Duds (`explosive/dud`): `Random.Range(0,1) < dudChance` → `BecomeDud` (On off, fizzle effect on
  it, killed after 1200 s); `RPC_Pickup` (MaxDistance 3): not while burning; a coin ≥ 0.5 and stuck
  relights it (2.5–3 s), else `itemToGive` to the player and `Kill`. Save: `dudExplosive
  .fuseTimeLeft`; C4 (`RFTimedExplosive`): `explosive.creatorID`.
- `SV_Launch` (rocket launcher): VerifyClientAttack, reload cooldown, magazine −1, the Attack
  signal, eye/dir (or the server's eyes), ValidateEyePos, aim cone `aimCone` (2.25) + ammo
  spread (`insideUnitCircle`: rejection-sampled), spawn 1 m ahead (or 0.1 m short of a wall),
  `InitializeVelocity(dir × speed × initialSpeedMultiplier)`, cooldown `repeatDelay`, condition
  −Range(1, 2).
- Numbers the tests pin (26139947 protection.json): C4 550 Explosion → stone wall (Explosion 0.5)
  275 a charge, two break 500; wood wall (0.1) 495 kills 250. Satchel 75 Explosion + 200 Blunt +
  200 Stab → stone 37.5 + 4 + 10 = 51.5 (ten for a wall). Rocket 275 Explosion + 75 Blunt inside
  `minExplosionRadius` 1 → stone 139.
- Water (`explosive/water`, every 0.5 s from `WaterFactor` 0.5): a beancan becomes a dud, a flare or
  firecracker explodes.
- Not ported: RF frequencies/detonators, `CheckClippingThroughWalls`, the ducked-player head check, vehicles,
  wallpaper, AI blinding/noise, seismic sensors, `ItemOwnershipShare`, beancan tumble (no angular
  velocity), `ServerThrow` (NPCs), splash (`DoSplash`), DecorDeployable stick refusal.

### Tests (`tests::weapons`, `tests::explosives`, `tests::explosive_fall`, fixture `tests::weapons_fixture`)

Bow reload (1 arrow from 10) and an arrow at 0.7 m into B's chest: 55 → 5, the arrow parented to
B's bone (snapshot `parent`, local pose, Reserved1); an arrow in the ground stays at the hit and
is picked up (10 again); breakProbability 1 leaves nothing; the thrown rock leaves the belt, lands
as the same item (condition 96, same held entity), is picked up; thrown at B's head 10 × 1.5 = 15;
a 40 m/s rock is refused but gone; the spear on a jacket 15. C4 on a stone wall 275 twice →
broken; a thrown satchel flies onto the wall, sticks, 51.5; a dud fizzles, refuses pickup while
burning, comes back after; a satchel at the thrower's feet kills (no wounding); C4 on a twig
foundation breaks it and its wall collapses; a rocket flies 4.5 m into the wall: 139.
`tests::explosive_fall`: C4 whose wall dies falls from rest (v.y = −9.81/16 per step), then the
rest tick and six more; a pinned fall takes over at the first contact.

## Corpses

- Gathering: a hit player corpse restarts its despawn clock and is gathered
  (`BaseCorpse.OnAttacked`, `animal::corpse::on_attacked`): its prefab's
  `HumanBodyResourceDispenser` (humanmeat 5, bones 10, skull 1) plus `fat.animal` 2 +
  ⌊secondsAlive / 180⌋ (≤ 20) from `BasePlayer.CreateCorpse` (`combat::corpse::init_dispenser`; an
  NPC's or a loaded corpse's: the prefab's alone). Not ported: the skull's name and "Gutted by"
  ownership (`OverrideOwnership`; needs `Item.name` and the phrase token).
- Colliders (`combat::corpse_box`): `BaseCorpse.SetupRigidBody` gives a corpse whose root has no
  collider a BoxCollider of its `prefabRagdoll`'s `Ragdoll.primaryBody` box (size × 2, same
  centre). Data: `out/combat/<build>/corpses.json` (`placebake --bundles … --entities
  <truth>/entities.json --weapons-out FILE --corpses-out FILE`): per BaseCorpse prefab its root
  layer, `hasCollider` and that box (player_corpse: pelvis 0.094 × 0.152 × 0.387, layer 9
  Ragdoll). Spawned and restored corpses get it (`runtime::install_world_data` adds it to the
  save's corpses once the combat data is in). The box follows the body as `item_physics` moves it
  (its sweeps ignore it). Melee never tests it: a corpse is `IsOnMovingObject` (`syncPosition`),
  which skips `OverlapSphereHasEntity` (`melee::check`). Not ported: the world pose of a parented
  corpse (one on an elevator gets its local position), `PushRagdoll`.
- Player corpse spawn and despawn (`OnDied`): COMBAT-DAMAGE.md § Flow; looting: docs/server/NPCS.md.
