# Combat: guns, projectiles, bows and throwables

Part of docs/server/COMBAT.md (hit bones and the damage model there).

## Guns and projectiles (`guns/`, W2)

### Data

- `truth::projectile`: `BaseProjectile` + `AttackEntity` fields of a gun prefab
  (`Fields::projectile`: delays, reload timings, magazine definition, `attackFX`, damage/distance
  scales) and an ammo item's `ItemModProjectile` with its resolved `Projectile` prefab
  (`ItemDefinition::ammo`: ammo type flags, velocity ± spread, `barrelConditionLoss`,
  `projectileObject`, damage types, `damageDistances`/`damageMultipliers`, drag, gravity,
  thickness, `initialDistance`, penetration). `ProtectionProperties.density` is read too
  (`Protections::density`, `PenetrationResistance`).

### The gun (`magazine`, `fire`, `reload`, `load`)

- `Magazine` on the held entity: `BaseProjectile.ServerInit` (built-in size → capacity; the
  prefab's contents and ammo type — an admin-given AK has 4 rounds). `BaseProjectile.Save` sends
  `primaryMagazine` to the owner only. `SetAmmoCount` dirties the item: `Item.Save.ammoCount` is
  `contents + 1` (mirrored on `Item::ammo_count`).
- `CLProject` (`IsActiveItem`; decode failure kicks "RPC Error in CLProject"):
  `VerifyClientAttack` (owner, alive, not wounded, awake, `desyncTimeRaw ≤ 0.8`, item unbroken, no
  attack cooldown), reload-finished cooldown, empty magazine, ammo mismatch, ammo −1, mod missing,
  count; `SignalBroadcast(Attack, "", shooter, attackFX, maxAttackEffectDistance)` (signal to the
  group, the fallback effect to non-networked subscribers and to players within range outside
  the group); `CleanupExpiredProjectiles`; per projectile duplicate id, `ValidateEyePos`
  (`eye_protection` 4: tick-history distance with `eye_forgiveness` when moving, altitude, eye LOS
  radius 0.158, noclip cast), `NoteFiredProjectile` (speed within velocity ± spread × 0.5/1.5) and
  `CreateProjectileEffectClientside` (Effect type Projectile, origin = start, normal = velocity,
  number = seed, `sourceEntity` = gun, scale 1); then `StartAttackCooldown(repeatDelay ×
  burst scale + animationDelay)`, `MarkHostileFor` → `SetHostileLength(max(60, left))`,
  `UpdateItemCondition` (0.25 + barrel loss).
- `StartReload` / `Reload` / `ServerFractionalReloadInsert` with vanilla's reload clock and
  ReloadHack checks (T−/T+ windows, skipped requests, fractional rate), `TryReload` from main →
  belt → wear stacks (ammo switching refunds the old type), `SwitchAmmoTo`, `ToggleFireMode`
  (`CallsPerSecond(2)`, `EntityFlags`), `unload_ammo` (`ItemCmd`).
- `BaseProjectile.BurstToggle` is `Reserved6` = 0x4000 (not 0x1000, `Broken`).

### Projectile reports (`fired`, `update`, `attack`, `attack_check`, `los`)

`FiredProjectiles` on the player (`BasePlayer.firedProjectiles`), all checks at
`projectile_protection` 6 with 26139947's `antihack.projectile_*` defaults:

- `OnProjectileUpdate`: NaN, missing id, 8 s lifetime, ricochet; distance from the start
  (`initialDistance + maxTime × speed`), desync (> 1 s), the 1/32 s velocity window, LOS from the
  last position (backtracked 0.01 m), `SimulateProjectile` + trajectory mismatch accumulation,
  velocity replaced by the simulated one. `OnProjectileRicochet` counts ricochets.
- `OnProjectileAttack` → `HitInfo.LoadFromAttack` + the projectile fields (`HitInfo::projectile`:
  id, hits, distance, integrity, travel time, trajectory mismatch, simulated velocity, prefab,
  ammo) → checks: NaN, missing id, integrity, lifetime, ricochet, zero hit velocity; network range,
  bone (players), water, player tick-history / entity bounds distance, too fast / too far /
  desync, start/end/update trajectory (2 m / 0.02 m), angle (60°) and velocity (×1.1) change,
  update limit (4), `LineOfSightBasic` + `LineOfSightDetailed`, player LOS (0.2 m forgiveness).
  A valid hit advances the record, `Projectile.CalculateDamage` (distance falloff), integrity
  (water loss, else `PenetrationResistance / penetrationPower`, players and world hits stop),
  then within `projectile_damagedepth` 2 `OnAttacked`, then `Effect.server.ImpactEffect`.
- Every rejection logs `AntiHack ProjectileHack|EyeHack|ReloadHack|AttackHack|CooldownHack: …`
  under target `rsf_server::validate` (`projectile_penalty`/`eye_penalty` are 0: no violation
  level).

### Into the damage model

- `guns::attack::register_hit` returns the validated `HitInfo` (`ProjectileStrike`); the RPC path
  hands it to `melee::on_attacked(world, target, &mut info)` (COMBAT-DAMAGE.md § Flow). A
  projectile hit has `info.projectile.is_some()` (`HitInfo.IsProjectile()`), `damage_types` filled
  by `CalculateDamage`, `hit_bone` from the client, `initiator`/`weapon`/`source` set.
- "Bone is invalid" uses `combat::skeleton::skeleton_lookup` (COMBAT.md § Hit bones): a player hit
  whose bone is `area::NONE`. `guns::verify::WOUNDED` is `PlayerFlags.Wounded`.

### Oracle and tests

- Vanilla per shot (corpus `2026-10-24-vanilla-build-realclient-2`, `task replay:new N=2`):
  `SignalFromServerEx(Attack, "", userid)` on the gun, the `riflebullet` Projectile effect,
  `SetHostileLength(60)`, then the belt's `UpdatedItemContainer` (condition −0.25, `ammoCount`).
  Replay gotcha: ours handles a CLProject and the OnProjectileUpdate 1 ms after it in one loop, so
  the signal lands in the update's window as `(held)`; neighbour cancellation treats
  `(held)`/`(target)` as the same entity (`tools/replay/src/align.rs`).
- Headless tests (`tests/guns.rs`, fixture `tests/guns_fixture.rs` with 26139947's AK and rifle
  ammo): a shot's responses and ammo/condition; cooldown and empty-magazine refusals; reload
  timing and inventory consumption; a valid hit's `HitInfo` (50 Bullet at 9.6 m, integrity 1 →
  0.5 through a density-1 barrel) and the barrel's death through `OnAttacked`; rejections for too
  fast, too far, off trajectory, through a wall, too old; a mid-flight update on the simulated path.

### Open

- No weapon mods/attachments (`ProjectileWeaponMod`: silencers, burst mods, magazine/aim scales),
  gestures (`InGesture`), mounts/parents (`projectile_positionoffset`, parented player distance),
  NPC targets, water map (`WaterLevel.Test` is the ocean at rest), shields.
- `ItemModProjectileMod` hits (explosive/incendiary ammo); `ServerUse` for turrets (NPCs': pinned
  replays only, docs/server/NPCS.md).
- Held entities hang on `r_prop` from creation; vanilla parents a holstered gun to its holster
  bone first (snapshot `parent.bone`; not compared by replay).
- Estimated velocity is not reset on respawn.

## Bows and throwables (`weapons/`, M5 W2)

Vanilla: BowWeapon.cs, ArrowWeapon.cs, BaseMelee.cs (`CLProject`), BasePlayer.cs
(`NoteFiredProjectile`, `OnProjectileAttack`, `CreateWorldProjectile` 9668), Item.cs
(`CreateWorldObject`), DroppedItem.cs (`StickIn`, `OnParentRemoved`).

- Data: `ProjectileDef` adds `breakProbability`, `conditionLoss`, `stickProbability` and
  `damageProperties` (items.json `projectile`); `truth::weapon` holds `BaseMelee`'s
  `canThrowAsProjectile`/`ThrowFullStack`/`deployableDamageOverrides`.
- Bows (`bow`): `BowReload` (IsActiveItem) = `TryReloadMagazine` at once; the shot is the gun's
  `CLProject`. `ArrowWeapon`/`BaseLauncher.ForceSendMagazine`: their magazine goes to every viewer.
  The crossbow reloads like a gun.
- `HitInfo.damageProperties` is the projectile prefab's on a projectile hit (Damage.Arrow,
  Damage.Throwable: head ×1.5, else Damage.Default), the melee weapon's otherwise.
- Throws (`throw`, `BaseMelee.CLProject`): VerifyClientAttack, `canThrowAsProjectile`, the item's
  `ItemModProjectile`, exactly one projectile (two kick: repeated-element limit 1), duplicate id,
  ValidateEyePos, speed within `velocity ± spread` × (1 ∓ 0.5), then `NoteFiredProjectile` with
  `Projectile.Modifier.Default` and the Projectile effect (no source entity). The item leaves the
  inventory even when the projectile was refused: the whole stack (`ThrowFullStack`: its held
  entity unparented, kept with the item as `pickupItem`) or one (`UseItem`).
- Spent projectile (`world_projectile`, inside `OnProjectileAttack` before `OnAttacked`, integrity
  0 and `remainInWorld`): the pickup item or a new one; `breakProbability` roll → created and
  gibbed; `conditionLoss × 100` (a rock loses 4; broken → gibbed); `stickProbability` roll →
  stuck: unparented on a world hit, else parented to the hit entity (bone hit: `HitNormalLocal`
  facing, else the velocity in the entity's frame), `StickIn` (Reserved1, a second snapshot);
  else loose at the hit point. A parent that dies leaves it unparented without the flag.
  World items are `generic_world` DroppedItems (`weapons::world_object`), parented ones carry
  `parent {uid, bone}` and the local pose in their snapshot. Pickup is `WorldItem.Pickup`.
- Not ported: `UpdateFireFlag` (fire arrows), `CLEntityThrow` (`ItemModEntityThrow`), water
  (`IsHeadUnderwater`), mounts/parents, `IdleDestroy`. A loose world projectile (and one whose
  parent died) falls and settles through W4's `item_physics` (docs/server/METABOLISM.md), from
  rest: vanilla's `AddForce(dir × 200)` needs `DroppedItem.UpdateItemMass` (TODO). Explosives
  keep their own swept-sphere flight (`flight`: it needs the hit entity to stick to); it steps at
  `physics.steps` 16 (1/16 s, as `melee::check`) where `item_physics` uses Unity's 0.02 — one of
  the two is wrong for the server; the recording settles it.
- Tests: COMBAT.md § Explosives (`tests::weapons`).
