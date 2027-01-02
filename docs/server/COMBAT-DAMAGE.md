# Combat: damage, death, respawn

Part of docs/server/COMBAT.md (vanilla citations, damage data, hit bones there).

## Flow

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
- Safe zones (`safe_zone`; players and NPC players): nobody else's attack hurts who stands in one and isn't hostile, a
  player standing in one hurts nobody (an NPC does), and a player or NPC player attacking from or into one is hostile for
  300 s. Animals and `ScientistNPC2` are no `BasePlayer`s: zones don't protect them.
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
  mount's counter / `secondsInMonument` (topology 0x400 or a shouldDisplayOnMap monument's
  bounds, per-world `monuments.{size}.{seed}.json`) / `secondsSwimming` once UpdateTimeCategory
  flagged it (a window replay applies vanilla's recorded UpdateRichPresenceState sends instead of
  ours' 7–14 s sample, off under det: `life_story::presence_pins`), to `secondsSleeping`
  while asleep, else `estimatedSpeed × dt` (on the ground) to `metersRun`/`metersWalked`.
  Offline sleepers count nothing. A replayed window with SaveClockTap `frames` runs vanilla's
  frames instead (`clocks::frames`: each frame's f32 `deltaTime` once the next frame began, shifted
  by the replay's 1 ms packet delay, with its `RunQueue`). Frames run on the pins' clock, as the
  packets do (`clocks.frame_origin` = vanilla's `Time.time` at the origin; a window opens a save
  gap late, so the raw `Time.time` would put every frame ~0.08 s ahead of its packets). The end
  save also counts the frames vanilla ran between the
  last packet and its save (`life_story::at_save`). Captures without per-packet `f`/`tt` stamps
  keep ±1–3 frames per join/respawn/leave boundary. A sleeper loaded into a window starts with
  the category where it lies (vanilla's long-lived object kept its flags; `time_category`).
- Life story stats (`entity::player_life`, ports of LifeStoryShotFired/ShotHit/Kill): `weaponStats`
  per short prefab name, `killedPlayers`/`killedScientists`/`killedAnimals`; animal and scientist
  `deathStatName` (`animal::life_stats`, `npc::damage::killer_stats`); instrument notes
  (`deployable::media::sound`). Not ported (host feature absent): excavator (official-server
  gate), vine distance, horse, recycler, blueprints, missions, fishing, shark, tunnel dweller,
  cards, MLRS.
  `estimatedVelocity` divides by the tick's dt
  per component, as Unity's `Vector3 / float` (not × 1/dt).
  `timeBorn` is `Epoch.Current` on vanilla's recorded wall clock (`persist::epoch_at`, pins
  `clock_ticks.wall`); RespawnAt's `respawnId` is a hash (`combat::respawn::RespawnId`; vanilla's
  is a random GUID, allow-listed).
- Console (`combat::commands`): `kill` = `Hurt(1000, Suicide, self)` unprotected (no wounding;
  60 s cooldown unless admin/developer), admin `injure` = `BecomeWounded` (a crawler goes
  incapacitated; refused while incapacitated, asleep or mounted), admin `recover` =
  `StopWounded`. Bots use all three.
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

## Melee on players

The PlayerAttack path (`melee::check`, docs/server/GATHER.md) already ran the player checks
(bone valid, entity and tick-history distance, LOS to eyes/centre) into `combat::player`. Tests
pin a spear (25 Stab) on a wood jacket (Stab 0.4): 15; the rock's numbers are in § Tests.

## Tests (`tests::damage`, `tests::damage_structure`)

Rock (10 Blunt) on a 55 hp player: body 10, head 20, knee 7.5; an unknown bone rejected; wood
helmet + jacket: head 10 × 0.75 × 2 = 15, stomach 10 × 0.6 = 6, condition −2.5 / −4; lethal hit →
crawling (7–11 hp) with the rock dropped, a head hit kills, the corpse holds jacket and torch,
`respawn` restores 55 hp and the default items; a downed player recovers or dies after 40–50 s;
a twig wall takes 2 a hit (BlockTwig Blunt 0.8), the twig foundation shot to 0 gibs and its wall
collapses.

## Not ported

Backpack looting (`RPC_OpenLoot`), the persistence database file (life stories are in memory),
the broken-headgear drop, armor slots, PvE, god mode, game modes, modifiers, water
guns, bee stings, wallpaper, the large medkit's auto-revive, sleeping-bag respawn options, the
combat convars are constants (`combat::convars`), vanilla's cached clothing base protection
(computed per hit here).

## Replay gotchas (botfarm wounding)

- `rewounddelay` across the window's save: a bot wounded and recovered before the save dies
  outright in vanilla; pinned (`wounded_before`, § Flow).
- `MedicalTool` deploy cooldown: `AttackEntity.OnHeldChanged`'s `deployDelay × 0.9` applies to
  medical tools too (else a `UseOther` vanilla refused revives a downed bot).
- NPC strikes (scarecrows slash 16 Slash every ~3 s, throw beancans): replays pin their hits
  (`npc_hits`, docs/server/NPCS.md). `BaseMelee.ServerUse_Strike`'s HitInfo has no weapon: a
  lethal NPC slash kills, never downs; its Flesh `ImpactEffect` (`fleshbloodimpact`) follows.
  Bites of nearby animals land in both pins: split by type, else they land twice.
- Fall damage: bots never send `OnPlayerLanded` (and admin `teleportpos` hurts nobody); real
  clients do.
- Spear cooldowns end ~0.03 s late in replays: `CalculateCooldownTime`'s frame term is vanilla's
  `max(deltaTime, smoothDeltaTime)` (~0.031 s at botfarm load) but our lockstep step's Δt
  (~0.0001 s); needs a recorded frame-time pin.
- Other hit-timing shifts come from AntiHack `MeleeHack: Line of sight player` / cooldown
  refusals and player occlusion, which move who downs whom.
