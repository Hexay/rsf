# rsf-server — combat

M4 (docs/design/M4.md). Vanilla citations are build 26139947 (`out/decomp/26139947/src/`).
Melee lives in docs/server/GATHER.md § Melee; the damage model after a `HitInfo` (player hurt,
wounded/death, building damage) is W3's.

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

### Interface for W3

- `guns::attack::register_hit` returns the validated `HitInfo` (`ProjectileStrike`); the RPC path
  hands it to `melee::on_attacked(world, target, &mut info)` — the hurt path W3 owns. A projectile
  hit has `info.projectile.is_some()` (`HitInfo.IsProjectile()`), `damage_types` filled by
  `CalculateDamage`, `hit_bone` from the client, `initiator`/`weapon`/`source` set.
- `guns::hitbox::bone_area(world, target, bone) -> Option<i32>` is `BaseCombatEntity.SkeletonLookup`
  (`HitArea` flags); stubbed (any non-zero bone = chest). W3 replaces its body with the player
  prefab's `SkeletonProperties`. `guns::verify::WOUNDED` is `PlayerFlags.Wounded`.

### Oracle and status (2026-10-24)

- Corpus `2026-10-24-vanilla-build-realclient-2`: the admin-given AK's 4 shots (4 rounds, no
  reload, nothing hit). Vanilla per shot: `SignalFromServerEx(Attack, "", userid)` on the gun,
  the `riflebullet` Projectile effect, `SetHostileLength(60)`, then the belt's
  `UpdatedItemContainer` (condition −0.25, `ammoCount` 4→1). `task replay:new N=2
  MODS=76561199362959075`: 0 of 116 actions differ with the CLProject/OnProjectileUpdate
  allow-list entries removed, 0 corrections, no `rsf_server::validate` rejection of the 4 shots or
  their updates. Replay gotcha: ours handles a CLProject and the OnProjectileUpdate 1 ms after it in
  one loop, so the signal lands in the update's window as `(held)`; neighbour cancellation treats
  `(held)`/`(target)` as the same entity (`tools/replay/src/align.rs`).
- Session 1 (`task replay:new N=1`): unchanged, 0 of 144 differ, 0 corrections.
- Headless tests (`tests/guns.rs`, fixture `tests/guns_fixture.rs` with 26139947's AK and rifle
  ammo): a shot's responses and ammo/condition; cooldown and empty-magazine refusals; reload
  timing and inventory consumption; a valid hit's `HitInfo` (50 Bullet at 9.6 m, integrity 1 →
  0.5 through a density-1 barrel) and the barrel's death through `OnAttacked`; rejections for too
  fast, too far, off trajectory, through a wall, too old; a mid-flight update on the simulated path.

### What a vanilla PvP oracle session must contain

Recorded on local vanilla 26139947 (`tools/tap-run.ps1`, docs/corpus/CORPUS.md), the shooter a
real client, the target a second account (real client or our headless client), both captured:

1. Crafted or given guns with **inventory ammo**: a full `StartReload` → `Reload`, a reload started
   while empty, `SwitchAmmoTo` (e.g. rifle → HV), `unload_ammo`, a pistol or bolt (semi-auto,
   different repeat delay) and a shotgun (several projectiles per `CLProject`).
2. Shots that **hit the other player** at three ranges (< 20 m, 20–100 m, > 100 m: damage falloff),
   on head, chest and limbs (bone areas for W3's hitboxes), with and without armour, until
   wounded, then killed (W3's wounded/death/corpse).
3. Shots at a moving target (strafing/jumping: tick-history distance) and while the shooter moves.
4. Hits on building blocks of several grades and a deployable (penetration, W3 damage), a bullet
   through a thin wood wall into something behind it (two `OnProjectileAttack` of one id),
   ricochets off metal/stone (`OnProjectileRicochet`), and a water hit.
5. Long shots with several `OnProjectileUpdate`s (bullet drop over > 150 m).
6. Optionally a deliberately bad shot: firing during the reload animation, or after a holster swap
   (deploy cooldown), to pin vanilla's refusals.

Note: the shooter must not be a moderator for the AntiHack-exact parts (vanilla still runs these
checks for admins, but admin noclip changes the movement corrections around them); record the
second account's userid in CORPUS.md.

### Open

- No weapon mods/attachments (`ProjectileWeaponMod`: silencers, burst mods, magazine/aim scales),
  gestures (`InGesture`), mounts/parents (`projectile_positionoffset`, parented player distance),
  NPC targets, water map (`WaterLevel.Test` is the ocean at rest), shields.
- `remainInWorld` projectiles (arrows, `CreateWorldProjectile`) and `ItemModProjectileMod` hits
  (explosive/incendiary ammo); `ServerUse` (turrets/NPCs).
- Held entities hang on `r_prop` from creation; vanilla parents a holstered gun to its holster
  bone first (snapshot `parent.bone`; not compared by replay).
- Estimated velocity is not reset on respawn (W3's respawn path).
