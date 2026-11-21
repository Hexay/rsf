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
  `SetHostileLength` to them, and the time left again at each EnterGame — a respawn keeps it;
  one window per player, `combat::state`, shots included) when the target has `markAttackerHostile`, `SetJustAttacked`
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
  a gun unless headshot, else fall/bite/bleeding/hunger/thirst/poison; not asleep, not mounted,
  in no hurt trigger's contents (a scrap heli's Fall kill trigger kills outright), not within
  `rewounddelay` 60 s of the last wound start — which a botfarm window's save lacks: replays pin
  it, `combat::pins` `wounded_before`, docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)) → crawling (health `Random.Range(int 7, int 12)`, 40–50 s) or
  incapacitated (fall: 2–6 hp, 10–25 s), `CLIENT_GetWoundedInformation`; `WoundingTick` each
  second, then the recovery roll (0.2 + food bonus 0.075; incapacitated 0.1) or death.
- `BasePlayer.OnDied`: `PlayerCorpse` (player_corpse.prefab at the centre, `eyes.bodyRotation`;
  main, wear, belt move into three new containers; `storageBox` = the wear container; removed
  after `server.corpsedespawn` 300 s, its leftovers then dropped into an `item_drop_backpack` with
  the dead player's name and id, `RemoveMe` after 9600 s: `combat::corpse::drop_items`,
  `combat::drop_container`; the drop's slot order is `TakeFractionOfItems`': per container its
  stacks last to first, then its single items shuffled from one `Random.Range` draw, site
  `ItemContainer.RemoveFractionOfContainer`, pinned in captures from 2026-11-04 on; the corpse's
  `streamerName` = `RandomUsernames.Get(userID)`, `truth::usernames`), `Strip`, the `echo You died: …` line (a non-player killer named by
  `Categorize()`: "Bear", "Polarbear", …, else "entity"), the dead snapshot, the life
  story's end (death info: attacker, distance, weapon, bone; also kept per user,
  `combat::persistence`), the death marker (`Server_LogDeathMarker` → `Client_AddNewDeathMarker`;
  kept per user, listed in `Client_ReceiveMarkers` until `Server_ClearMapMarkers`:
  `combat::death_marker`; `Server_ClearPointsOfInterest` = its `TeamUpdate`, no POIs are kept), `OnRespawnInformation` with the previous life, RPC `OnDied`. A crawler
  that dies gets 2–6 health back from `StopWounded` (vanilla does too).
- Respawn: console `respawn` (`global.respawn`, 5 s cooldown) → `Respawn` → `RespawnAt`
  (`combat::respawn::on_respawn_at` clears the wound state, resets the metabolism, starts the
  life story); health `StartHealth` = `Random.Range(50, 60)` (site `BasePlayer.StartHealth`, or
  the replay's `start_health` pin).
- Life story counters (`entity::life_story::update`, port of LifeStoryUpdate): every frame,
  before the frame's messages, each connected player's life adds `Time.deltaTime` to
  `secondsAlive`, to `secondsWilderness` / `secondsInBase` (building-authed at its bounds) / the
  mount's counter once UpdateTimeCategory flagged it (not ported: `secondsInMonument`, needs
  MonumentInfo bounds; swimming), to `secondsSleeping`
  while asleep, else `estimatedSpeed × dt` (on the ground) to `metersRun`/`metersWalked`.
  Offline sleepers count nothing. A replayed window with SaveClockTap `frames` runs vanilla's
  frames instead (`clocks::frames`: each frame's f32 `deltaTime` once the next frame began, shifted
  by the replay's 1 ms packet delay, with its `RunQueue`). Frames run on the pins' clock, as the
  packets do (`clocks.frame_origin` = vanilla's `Time.time` at the origin; a window opens a save
  gap late, so the raw `Time.time` put every frame ~0.08 s ahead of its packets: lives started and
  woke 16–20 frames off, hunt-12). The end save also counts the frames vanilla ran between the
  last packet and its save (`life_story::at_save`). Captures without per-packet `f`/`tt` stamps
  keep ±1–3 frames per join/respawn/leave boundary. A sleeper loaded into a window starts with
  the category where it lies (vanilla's long-lived object kept its flags; `time_category`).
  `estimatedVelocity` divides by the tick's dt
  per component, as Unity's `Vector3 / float` (not × 1/dt).
  `timeBorn` is `Epoch.Current` on vanilla's recorded wall clock (`persist::epoch_at`, pins
  `clock_ticks.wall`); RespawnAt's `respawnId` is a hash (`combat::respawn::RespawnId`; vanilla's
  is a random GUID, allow-listed).
- Console (`combat::commands`): `kill` = `Hurt(1000, Suicide, self)` unprotected (no wounding;
  60 s cooldown unless admin/developer), admin `injure` = `BecomeWounded` (a crawler goes
  incapacitated; refused while incapacitated, asleep or mounted), admin `recover` =
  `StopWounded`. Bots use all three; before them every bot `kill` left the player alive.
- Health on load (`hurt::server_init`): clamped to `MaxHealth` = the saved `maxHealthOverride`,
  else a vehicle module's item `condition.max` (`BaseVehicleModule.MaxHealth`; their prefabs'
  `startHealth` is 0), else `startHealth`.
- Fall damage (`combat::fall`): `OnPlayerLanded(velocity)` → `ApplyFallDamageFromVelocity`:
  `f = InverseLerp(−15, −100, v)`, bleeding `+ f × 0.5`, `Hurt(f × 500, Fall)`, the
  `fx/player/fall-damage` effect above 20 [inferred path]. A fall wound incapacitates. The
  server's own `ServerFall` (sleepers, incapacitated; `entity::server_fall`: sphere cast, else
  ray, else 0.1 s fall steps) lands with `ApplyFallDamageFromVelocity`. Admin
  `teleportpos` sets no fall state: only the client's report hurts.
- Snapshots (`entity::save`): another player's health reads 100 and its spectating flag is
  cleared unless the viewer is an admin (`BasePlayer.Save`'s `flag3`) — botfarm bots are, so
  they see each other's real health. A dead player that disconnects is killed; its user's next join is a new player
  that stays dead on the death screen (it has a previous life) until `respawn`.
- Metabolism: the full `PlayerMetabolism` (`crate::metabolism`, docs/server/METABOLISM.md);
  `combat::metabolism` is the damage model's handle on it (bleeding, `pending_health`, sends).

### Tests (`tests::damage`, `tests::damage_structure`)

Rock (10 Blunt) on a 55 hp player: body 10, head 20, knee 7.5; an unknown bone rejected; wood
helmet + jacket: head 10 × 0.75 × 2 = 15, stomach 10 × 0.6 = 6, condition −2.5 / −4; lethal hit →
crawling (7–11 hp) with the rock dropped, a head hit kills, the corpse holds jacket and torch,
`respawn` restores 55 hp and the default items; a downed player recovers or dies after 40–50 s;
a twig wall takes 2 a hit (BlockTwig Blunt 0.8), the twig foundation shot to 0 gibs and its wall
collapses.

### Not ported

Corpse and backpack looting (`RPC_LootCorpse`,
`RPC_OpenLoot`), the persistence database file (life stories are in memory), `DropBackpackOnDeath`, corpse
physics (corpses stay where spawned; dropped items fall, docs/server/METABOLISM.md), `RandomUsernames` (`streamerName` ""), the broken-headgear
drop, armor slots, safe zones, PvE, god mode, game modes, modifiers, water guns, bee stings,
wallpaper, `LifeStoryShotHit` weapon stats, the large medkit's auto-revive, sleeping-bag
respawn options, the combat convars are constants
(`combat::convars`), vanilla's cached clothing base protection (computed per hit here).

### Botfarm wounding (2026-10-29, batch-1 + speed-after2)

`capdiff health` per player, vanilla against ours. What made bots go down in one and not the
other:
- `rewounddelay` across the window's save (batch-1 s5): a bot that had been wounded and
  recovered before the save died outright in vanilla; ours downed it, and its later swings were
  refused as "Player down". Pinned (`wounded_before`, docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)).
- `MedicalTool` deploy cooldown (batch-1 s4): `AttackEntity.OnHeldChanged`'s `deployDelay × 0.9`
  was skipped for medical tools, so ours accepted a `UseOther` vanilla refused and revived a
  downed bot.
- Scarecrows (speed-after2): vanilla's Halloween `scarecrow.prefab` NPCs slash (16 Slash every
  ~3 s) and throw beancans at the bots; no NPC AI here, so replays pin their hits (`npc_hits`).
  `BaseMelee.ServerUse_Strike`'s HitInfo has no weapon: a lethal NPC slash kills, never downs;
  its Flesh `ImpactEffect` (`fleshbloodimpact`) follows. batch-2: bears beside the scarecrow put
  their bites in both pins, so they landed twice and bots died a bite early (now split by type).
  With that, the strike effect and ocean wetness: batch-2 15,406 → 14,239 differing, batch-1
  711 → 667 (2026-10-29). Left in the cluster: the scarecrow's own `Signal.Attack` and hurts
  (no NPC entity), Climate (15 °C vs vanilla's ~9 °C at the beach), and dropped-item stacking
  (`DroppedItem.OnDroppedOn`'s merge + `stack.world.fx`, ~3,000 destroys in s8/s16/s24).
  The bandit camp's sentries never fired at a bot (no Bullet damage in any window).
- Bear bites landed ~0.5 s late in windowed replays (puppets' clock, docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)).
- Fall damage: bots never send `OnPlayerLanded` (and admin `teleportpos` hurts nobody); real
  clients do (M5: 40 landings, none faster than −15 m/s). No drowning (no water) and no cold
  damage diverged.
- Left: hit timing shifts from AntiHack `MeleeHack: Line of sight player` / cooldown refusals
  and player occlusion (other streams), which move who downs whom. Spear cooldowns end ~0.03 s
  late in replays (hunt-9 s17/s27): `CalculateCooldownTime`'s frame term is vanilla's
  `max(deltaTime, smoothDeltaTime)` (~0.031 s at botfarm load) but our lockstep step's Δt
  (~0.0001 s); needs a recorded frame-time pin. Desync is ~0 on both sides.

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

### Into the damage model

- `guns::attack::register_hit` returns the validated `HitInfo` (`ProjectileStrike`); the RPC path
  hands it to `melee::on_attacked(world, target, &mut info)` (§ Damage). A projectile hit has
  `info.projectile.is_some()` (`HitInfo.IsProjectile()`), `damage_types` filled by
  `CalculateDamage`, `hit_bone` from the client, `initiator`/`weapon`/`source` set.
- "Bone is invalid" uses `combat::skeleton::skeleton_lookup` (§ Hit bones): a player hit whose bone
  is `area::NONE`. `guns::verify::WOUNDED` is `PlayerFlags.Wounded`.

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
- `ItemModProjectileMod` hits (explosive/incendiary ammo); `ServerUse` for turrets (NPCs': pinned
  replays only, docs/server/NPCS.md).
  (`remainInWorld` projectiles: § Bows and throwables, M5 W2.)
- Gotcha fixed in M5 W2: `BaseProjectile.BurstToggle` is `Reserved6` = 0x4000 (was 0x1000,
  `Broken`).
- Held entities hang on `r_prop` from creation; vanilla parents a holstered gun to its holster
  bone first (snapshot `parent.bone`; not compared by replay).
- Estimated velocity is not reset on respawn (W3's respawn path).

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

## Melee on players (M5 W2)

The PlayerAttack path (`melee::check`, docs/server/GATHER.md) already ran the player checks
(bone valid, entity and tick-history distance, LOS to eyes/centre) into `combat::player`. Tests
pin a spear (25 Stab) on a wood jacket (Stab 0.4): 15; the rock's numbers are in § Damage.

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
- `ServerInit`: `SetFuse(Random.Range(min, max))` (a dud ×0.334 at 15 %, ×3 at 15 % of the rest),
  Reserved2; a dud lights its wick (On). Fuses run in `weapons::frame` (Inbound, after
  `combat_tick`).
- Flight (`flight`, each 1/16 s): a rocket is `ServerProjectile.DoMovement` (gravity, cast along
  the new velocity on mask 1237003025, move along the old facing, `ProcessHit` → hit normal →
  `Explode`). A thrown charge is a swept sphere under gravity (PhysX damping) on that mask
  without layer 20 [inferred]; on contact `OnCollision`: `DoStick` onto an entity
  (`CanStickTo`: a dud only while burning), bounce effect; unstuck it stops (on a floor) or drops
  (off a wall) — a stand-in for PhysX until W4. Each step of a free body is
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
  our position minus vanilla's, so the explosion lands where vanilla's did. `fixed_grid`: vanilla
  steps every body on one `FixedUpdate` grid (the explosives' `EntityPosition.time` is
  `fixedTime`); the nearest recorded body's phase places a new or unstuck body's first step.
  Gotcha: the grid moves over a life (the game clock falls behind in hitches) — one phase per body.
  `game_lag`: a lasting rise of a body's send-minus-`fixedTime` is game time vanilla lost in a
  hitch; when the pins' clock passes it every body's next step moves later by it (`apply_lag`).
  Bodies: rockets (ammo/), mortar shells, cannonballs, thrown charges.
- Deadlines: `weapons::NextDue` (fuses, body steps, fireball `Think`s) feeds `Sim::next_deadline`,
  so they run on their own time, not the next packet's.
- `FireBall` (`fireball`, explosive 5.56's `fireball_small`): `InvokeRepeating(Think,
  Random(0, 1), tickRate)` from its spawn, `Think` stationary when it has not moved, then
  `DoRadialDamage` (heat `damagePerSecond × tickRate`, `SetJustAttacked` on every target each
  tick — no throttle). Pins `fireballs`: its first stationary `Think` is the periodic
  `Client_SetJustAttacked` series in the stationary snapshot's lag window (the snapshot trails
  it by up to a Network run), timed from the impact's client packet (the spawn snapshot trails
  that too). M5 (2026-10-27): the raid's C4 fall (8853: 25 body velocities, rest pose and blast
  point up to the stick offset below), both fireballs' ticks and the rocket all match vanilla.
  `estimatedVelocity` (2026-10-28): every tick, unmoved ones included, enters the tick path and
  finalizes (`UpdatePositionFromTick`/`UpdateRotationFromTick` set `TickNeedsFinalizing`), so a
  player standing still has 0 — ours skipped ticks without a new position and kept the last
  stride's (−1.27, 0, −0.41) m/s. Both M5 throws' `Client_ThrowResult` velocities now equal
  vanilla's bit for bit, as does the first flight step. Open: the stick point is still ~0.1 m
  off (8853: (−82.468, −100.054) vs (−82.424, −99.955)) — vanilla's is PhysX's contact point of
  the C4's box collider, ours the swept sphere's. A pinned fall therefore takes over at the step
  vanilla's last free-fall step was recorded (±½ step), not only at our first contact: off by
  those centimetres our sweep missed the ledge vanilla's box caught and the blast went 0.35 m
  lower (#394: 2 `RefreshSkin`s missing).
- `FlameThrower` (`weapons::flamethrower`, `flame_tick`; truth fields `truth::flamethrower`):
  `SetFiring` (costs 1 fuel), `DoReload` (low grade), `unload_ammo`, the 0.15 s `FlameTick` —
  fuel by `fuelPerSec`, a network update, a 0.3 m SphereCast along the body ray, two
  `DamageUtil.RadiusDamage` (shared port `weapons::radius_damage`, also the explosions'; owner
  spared, extended LOS; players ×`playerDamageMultiplier`), a fireball (creator = owner) every
  0.45 s past 1.1 m (in a replay with `fireballs` pins only a pinned one: hunt-13 s10's extra
  flamethrower fireball burned backpacks 4× vanilla's), condition. Fuel goes out as the primary magazine's contents and the item's
  `ammoCount`. Sim time for vanilla's `realtimeSinceStartup`; no NPC owners.
- `Chainsaw` (`weapons::chainsaw`, `chainsaw_fuel`; truth fields `truth::chainsaw`): engine
  `On` / attack `Busy` (`VerifyClientAttack` needs both) through `Server_StartEngine` (0.25 s of
  fuel, `engineStartChance` draw at site `Chainsaw.Server_StartEngine`, on after 3 failures),
  `Server_StopEngine`, `Server_SetAttacking`; 1 s `EngineTick` (0.05) / `AttackTick`
  (`fuelPerSec`) → `ReduceAmmo` (empty stops the engine); holstering stops it; `DoReload` only
  1.125–9 s (`reloadDuration` × ¼…2) after the client's `Reload` signal; hits set
  `Reserved8` flesh / `Reserved7` wood / `Reserved6` else, cleared 0.5 s later; `unload_ammo`;
  fuel saved as the primary magazine. NPC paths (`ServerNPCStart`, `ServerUse`) and
  `CollectedForCrafting` (also the flamethrower's) are not ported. `Jackhammer`
  (`weapons::jackhammer`): `Server_SetEngineStatus` (unguarded) = `Reserved8`, off on holster.
- FireBall beyond impacts (`fireball`, `fire_pins`): `TryToSpread` spawns `spreadSubEntity`
  0.25 m up, flung off a 45° cone at 5–8 m/s, at the parent's generation + 1
  (`SendMessage("SetGeneration", float)` does reach the `int` overload: vanilla's spread rolls
  fail at 0.83 for a grandchild, heli-main f6712); `DoRadialDamage` skips
  vehicles but siege weapons (×0.2) and NPCs when `ignoreNPC`. A fireball restored from the save
  runs `ServerInit` again (`lifecycle::server_init`), as vanilla's load does. Botfarm windows pin
  them (tools/replay `fire_saved`; both pins cover every `FireBall` prefab, `fire::is_fireball` —
  flamethrower fireballs were missed, so a saved one burned to its rolled lifetime and the
  flamethrower's `take_pin` found nothing): `saved_fireballs` = per saved uid one `Think` (the strongest
  0.5/0.3 s `Client_SetJustAttacked` grid among entities within 2 m, assigned greedily so
  neighbours split a victim's grids) and the destroy time; `fireball_spreads` = fireballs born
  0.25 m above where a fireball older than 1 s last lay (not its spawn: hunt-13 s35's heli
  fireballs rolled 1.5–5 m, so none of its 26 children pinned, 210 → 77 `SetJustAttacked`
  firsts), with their rest and lifetime; they leave `fireballs`, so an impact or heli death
  cannot take one. With vanilla's probes
  every fireball pin (saved, impact, spread) gets `think` = its first `FireBall.Think` record
  (`probe_fire.rs`; a `Think` hidden in a capped second restored), which replaces the wire
  estimates: hunt-11's saved fireballs had no grid at all, so ours thought on its own phase and
  the heat hits fell into other action windows. `IsStationary` is read off the probes too: a
  pin's `rest_at` (pins' clock, so an impact of ours a frame off vanilla's still rests on its
  grid) = midway between its last `Think` without a `DoRadialDamage` under it and its first
  with one (the snapshots' `rest_after` only bounds it, ~0.5 s late), and `fireball_unrest` (uid → pins'-clock `Think`s) = later `Think`s without
  one, where vanilla's PhysX nudged the resting ball (dropped items landing on it); ours skips
  the heat there (`fire_pins::unrest`). Both are replay-only pins of PhysX settling, which no
  seed reproduces; live, ours rests by its own body (`fireball::rolled`, `pos == last_pos`). hunt-12 s11: 24 → 1 `SetJustAttacked` firsts with the
  splash below. A splashed fireball goes out past `waterToExtinguish` (`liquid::splash`). A hit player corpse
  restarts its despawn clock and is gathered (`BaseCorpse.OnAttacked`, `animal::corpse::on_attacked`):
  its prefab's `HumanBodyResourceDispenser` (humanmeat 5, bones 10, skull 1) plus
  `fat.animal` 2 + ⌊secondsAlive / 180⌋ (≤ 20) from `BasePlayer.CreateCorpse`
  (`combat::corpse::init_dispenser`; an NPC's or a loaded corpse's: the prefab's alone). Not
  ported: the skull's name and "Gutted by" ownership (`OverrideOwnership`; needs `Item.name` and
  the phrase token).
- Corpse colliders (`combat::corpse_box`): `BaseCorpse.SetupRigidBody` gives a corpse whose root
  has no collider a BoxCollider of its `prefabRagdoll`'s `Ragdoll.primaryBody` box (size × 2, same
  centre). Data: `out/combat/<build>/corpses.json` (`placebake --bundles … --entities
  <truth>/entities.json --weapons-out FILE --corpses-out FILE`): per BaseCorpse prefab its root
  layer, `hasCollider` and that box (player_corpse: pelvis 0.094 × 0.152 × 0.387, layer 9
  Ragdoll). Spawned and restored corpses get it (`runtime::install_world_data` adds it to the save's
  corpses once the combat data is in). batch-3 s5: fire now reaches the seven saved corpses vanilla
  burned, 22–37 hits each against vanilla's 25–40. The box follows the body as `item_physics`
  moves it (its sweeps ignore it). Melee never tests it: a corpse is `IsOnMovingObject`
  (`syncPosition`), which skips `OverlapSphereHasEntity` (`melee::check`; hunt-11 s1 #117 hit
  1.1 m above vanilla's resting box). Not ported: the world pose of a parented corpse (one on an elevator gets its
  local position), `PushRagdoll`.
- `FlameExplosive` (`explosive::flame`: fire rockets, incendiary boulders, molotovs, napalm):
  before the base `Explode`, `numToCreate` `createOnExplode` fireballs at the explosive, each off
  an aim cone of `spreadAngle × spreadCurve(i/n)` around the impact normal (else up with
  `forceUpForExplosion`, else backwards) at `Range(min, max) × velocityCurve(i/n × Range(1,
  1.1))`, draws on `FlameExplosive.FlameExplode`. Deviation: `SetDelayedVelocity` applies 0.1 s
  after the spawn, ours at once; underwater = below the resting ocean. batch-1..3 hold no flame
  explosion (no `FlameExplode` draws), so it is unchecked against a recording.
- `Explode`: own collider off, the explosion effect broadcast to the global group (local or world
  offset, normal: forward/orientation/up, the hit normal for rockets), damage around its bounds
  centre, `Kill(Gib)`. `onlyDamageParent` (satchel, C4): `RadiusDamage` on 166144 (Deployed, AI,
  Vehicle World, Player Server; the combat parent spared), then — unless stuck to a building
  block — the closest live visible block takes `1 − clamp01((d − min)/(r − min))` of the damage
  (`Hurt`), and the combat parent the full damage (`Hurt`, no point: no DirectionProperties).
  Else `RadiusDamage` on 1210222849 (rockets, beancans). `RadiusDamage`: `Vis.Entities` (by net
  id), falloff from the closest bounds point, `IsVisible(pos)`, players `playerDamage`,
  `OnAttacked` after collecting. Explosion damage is no cause for wounding (EligibleForWounding).
- Duds (`dud`): `Random.Range(0,1) < dudChance` → `BecomeDud` (On off, fizzle effect on it,
  killed after 1200 s); `RPC_Pickup` (MaxDistance 3): not while burning; a coin ≥ 0.5 and stuck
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
- Not ported: RF frequencies/detonators, water (underwater effects, `becomeDudInWater`,
  `waterCausesExplosion`), `CheckClippingThroughWalls`, the ducked-player head check, vehicles,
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

### What the big real-client recording must contain (W2)

Two accounts on local vanilla 26139947, both captured (`tools/tap-run.ps1`), the attacker not a
moderator:

1. Hunting bow: craft/give arrows, `BowReload`, shots at B (chest, head, leg) and at the ground,
   one into a wall; walk to the arrows and pick them up (stuck flag, parent bone in the snapshot,
   broken ones' gib); a crossbow reload and shot.
2. Throws: the rock and a wooden spear thrown at the ground, at a wall and at B; pick them up
   (the condition loss, where a loose one comes to rest — W4's physics), a throw that misses
   everything (no OnProjectileAttack).
3. Melee on B with rock, spear and a salvaged sword, with and without a wood jacket/helmet.
4. Explosives, near a twig/wood/stone/metal wall and a foundation with a wall on it: C4 placed
   (DoDrop) and thrown, satchels placed and thrown (stuck on the wall, on the ground, on B;
   Client_ThrowResult/Client_BodyVelocity, the fuse flags), at least one dud (relit by pickup and
   picked up), beancans (bounce effect, ground blast), B standing 1, 2 and 4 m away (player
   damage falloff, death without wounding), a block destroyed and what it held collapsing.
5. Rocket launcher: reload, rockets into a wall, the ground and the air past their fuse; B within
   the blast radius.
