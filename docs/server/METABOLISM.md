# Metabolism, medical items, dropped-item physics (M5 W4)

`crates/rsf-server/src/metabolism/`, `crates/rsf-server/src/item_physics/`. Vanilla: build 26139947
(`out/decomp/26139947/src/Assembly-CSharp/`): PlayerMetabolism.cs, BaseMetabolism.cs,
MetabolismAttribute.cs, BasePlayer.cs (ConnectedPlayersUpdate 11104, GatherPlayersToUpdate 11070,
OnMedicalToolApplied 16703, CalculateRecoveryChance 16547), MedicalTool.cs, ItemModConsume.cs,
ItemModConsumable.cs, TriggerTemperature.cs, TriggerComfort.cs, DroppedItem.cs, Item.cs (Drop),
PlayerInventory.cs (GetDropVelocity).

## Metabolism

| Piece | Where |
|---|---|
| `MetabolismAttribute` (Add/Subtract/MoveTowards/HasChanged/HasGreatlyChanged, Fraction…) | `metabolism::attribute` |
| The player prefab's attributes (min/max/start), `Reset`, `ApplyChange`, `FindAttribute`, `UseHeart`, `Load` | `metabolism` (`Metabolism` component; values from `rsf-assets-scan --prefab assets/prefabs/player/player.prefab`) |
| `ServerUpdate` → `RunMetabolism` + `DoMetabolismDamage`, `BasePlayer.Heal` | `metabolism::update` |
| `Save` / `SaveDelta` / `GetChangedMask` / `SendChanges` (RPC `UpdateMetabolism`) | `metabolism::send` |
| `currentTemperature`, `currentComfort`, `radiationLevel`, clothing cold/water protection | `metabolism::environment` |
| `ItemModConsume.DoAction`'s effects | `metabolism::consume` (called from `item_mod`) |
| `combat::metabolism` | the damage model's handle (bleeding, pending_health, `send_changes`), re-exports |

- Every player gets a metabolism at `RespawnAt` (`Reset` + full snapshot). Start values are the
  start ranges' midpoints (calories 112.5, hydration 87.5), not `Random.Range` — the
  `START_HEALTH` convention (no RNG draw per spawn).
- **Cadence (gotcha).** Vanilla's per-player update admits a player only every second
  `serverTickInterval` (GatherPlayersToUpdate pushes `lastPlayerTick` past now, then waits a full
  interval more), so it runs at 8 Hz while each call adds 1/16 s: a metabolism tick every
  2.125 s of real time, of `delta` 1.0625. Corpus `UpdateMetabolism` cadence and values confirm it
  (2026-10-19 and both 2026-10-24 sessions). `update::server_update` models it with a per-player
  skip flag inside the 16 Hz Network schedule. Only the metabolism is gated so; the other
  per-player work (entity updates, inventory) still runs at 16 Hz.
- Every run: core temperature towards the environment (less wetness, plus clothing ColdExposure
  insulation and 5 × heartrate), comfort,
  regen (calories > 100, health < 60 % (+40 % × comfort), not bleeding, warm ≥ 10 °C, hydration >
  40, 10 s since attacked: `0.667 × (1 + kcal fraction/2)/5` hp/s, paid in calories and
  hydration), heart towards `0.05 + 0.75 × speed2D / 5.5`, the calorie burn and thirst, NoSprint,
  hot/cold heart, wetness drying, poison decay, radiation, `pending_health` 1 hp/s, oxygen.
  Damage (each a `Hurt` through `combat::player::hurt`, so `SetJustAttacked`, wounding and
  `pending_health × 10` loss apply): hunger ≤ 20 kcal, thirst ≤ 20, cold < 1 °C / −10 / −20, heat
  > 60, bleeding (⅓/s), poison, radiation, drowning.
- `SendChanges` runs after a tick or whenever dirty (`OnHealthChanged`, `ApplyChange`, the
  respawn's full snapshot), at the 8 Hz update; `BasePlayer.Hurt` also sends.
- Eating applies `ItemModConsumable.effects` scaled by the consumed share × condition, skipped
  above `onlyIfHealthLessThan` (health + pending fraction); negative Health is a Generic self-hit.
- `CalculateRecoveryChance` now reads the real calories/hydration (and the overfed chance).
- `BaseMelee` swings `UseHeart(heartStress × 0.2)`.

### Environment (seams)

- `ClimateTemperature` resource: `Climate.GetTemperature` everywhere, default 15 °C — vanilla's
  value without an initialised Climate. TODO the biome/time-of-day curves: `Climate` and its
  `ClimateParameters` live in the client asset scene ("BuildPlayer-AssetScene-world",
  `rsf_assets::sky`), not the server bundles, and need TOD sun zenith + biome blending.
- **Heat and comfort sources**: an entity with a `TemperatureTrigger { temperature, trigger_size,
  min_size, offset, on }` (TriggerTemperature, non-sunlight) or `ComfortTrigger { trigger_size,
  base_comfort, min_comfort_range, offset, on }` (TriggerComfort) next to its `Transform`.
  Campfires/furnaces (W1) attach them with their prefab's trigger values and flip `on` with the
  fire. Overlap = within `trigger_size + 0.5` (the player capsule); triggers fold in entity order.
- Not modelled: rain/snow and water (`WaterFactor` 0, `AirFactor` 1: no drowning), radiation zones
  (`TriggerRadiation` volumes are not in the baked data; rads come only from items), modifiers,
  god mode, safe zones, game modes, workbench flags (`craft::workbench` sets those), clothing
  move-speed reduction in `GetMaxSpeed`, offline metabolism for sleepers.

## Medical items (`metabolism::medical`)

- `MedicalTool.UseSelf` / `UseOther` (RPCs 2918424470 / 789049461, `IsActiveItem`):
  `VerifyClientAttack` (else a network update of the tool), `CanInteract`, item amount, (other:
  a player within 4 m, `canUseOnOther`), then `Reset` to the user, `GiveEffectsTo` →
  `OnMedicalToolApplied` (someone else's tool on a wounded player with `canRevive` →
  `StopWounded`; Health straight onto health, the rest `ApplyChange`), `UseItemAmount(1)`
  (`Client_OnPreDestroyViaItemSpent` to the group when used up, the item removed and its held
  entity killed), `StartAttackCooldown(repeatDelay)`.
- Data: `truth::medical` (`repeatDelay`, `canUseOnOther`, `canRevive` from entities.json) and
  `ItemDefinition::consumable` (the item's `ItemModConsumable.effects`). 26139947: bandage
  bleeding −50 / health +5 / poison −2, repeat 3 s; syringe health +15, HealthOverTime +20,
  rads −10, poison −5, repeat 1.5 s; the large medkit is eaten (`ItemModConsume`): health +10,
  HealthOverTime +100, bleeding −100, rads −20, poison −10.
- Not ported: `ServerUse` (NPCs), the large-medkit auto-revive in `WoundingTick` /
  `GetRecoveryChance`, missions, modifiers (`HorseGallopSpeed`).

## Dropped items with physics (`item_physics`) — deviation

Vanilla adds a Rigidbody to every `DroppedItem` (drag 0.1, angular drag 0.1, continuous
speculative collisions, `sleepThreshold` max(0.05, `physics.sleepthreshold`)) and PhysX moves it.
We have no rigid-body sim, so:

- An `ItemBody` (velocity, radius, drag) on the world item, stepped at a fixed 0.02 s (Unity's
  default `fixedDeltaTime`) in the Inbound schedule (`step_bodies`, at most 50 steps a frame).
- `integrate::step` (pure, reusable for W2's arrows/throwables): semi-implicit Euler gravity
  (−9.81), PhysX linear damping `v /= 1 + dt·drag`, a sphere sweep (`PhysicsWorld::spherecast`,
  mask 1218511105 = `DroppedItem.SettleOnGround`'s) that stops a 1 cm skin short of the first
  hit, the contact's inward normal velocity removed (no restitution) and Coulomb friction 0.6
  (the default PhysicMaterial) on the tangential rest from that normal impulse; the rest of the
  step then moves on with that velocity (up to 3 sweeps; a sweep starting in contact first steps
  1 skin off the surface), so a body slides down slopes steeper than tan⁻¹ 0.6 instead of sticking
  where it first touched (2026-10-27 M5 #420: the AK dropped on a 47° rock now slides to the
  player below and the pickup matches). A terrain-height floor catches what the sweep misses (the
  heightfield has no thickness); inside a `TerrainCollisionTrigger` volume
  (`PhysicsWorld::terrain_ignored`, docs/physics/PHYSICS.md) neither the terrain nor the floor
  holds it.
- The body is a sphere of radius 0.1 (generic_world.prefab's bounds extent) centred on the
  transform; no rotation, rolling or tumbling, no stacking merges (`OnDroppedOn`), no water
  drag/buoyancy, no waking once asleep (a body sleeps after 0.4 s in contact below the 0.05
  energy threshold and loses its `ItemBody`).
- Velocities: `ItemCmd` drop = `PlayerInventory.GetDropVelocity` (view forward turned by the
  client's angle, × 4), `GiveItem`/craft overflow = `BasePlayer.GetDropVelocity` (forward × 4),
  the death drop = `BasePlayer.Die`'s `(x, 0.2, z).normalized × 3` from its two draws, loot
  (`DropUtil.DropItems`) from rest; vanilla's `Vector3Ex.Range(-0.5, 0.5)` noise is left out (its
  mean; no RNG draw).
- **Networking**: nothing while it moves. The corpus has no `EntityPosition` for a falling dropped
  item (2026-10-19 cloth 7101: spawn snapshot at the eyes only, picked up 2 s later; 2026-10-24-1
  barrel drops: the spawn snapshot and one full update 42 ms later); clients simulate the fall
  themselves. Later snapshots carry the resting position.
- Oracle: the 2026-10-19 life-2 cloth drop (thrown at 4 m/s along yaw 196°, pitch 11° from
  (−171.6, 28.0, 53.2)) now lands within `IsVisible(3)` of where vanilla's player picked it up
  2 s later — the pickup that failed with the item hanging at eye height matches.
- Despawn (`world_item::start_despawn`, every `DroppedItem` ServerInit): `IdleDestroy` after
  `Item.GetDespawnDuration` — `server.itemdespawn_quick` 30 s for `quickDespawn` items (torches,
  maps), else min(max(despawnMultiplier, contents' sum), 24) × 300 s, the multiplier from
  `despawnRarity`/`rarity` (`truth::rarity`). A replay pins the timer to vanilla's observed
  lifetime when that is longer (`stream_pins` `despawns`, docs/net/REPLAY.md): vanilla's Invoke
  clock falls behind wall time in hitches (2026-10-27 M5: a torch and two debris lived 32.0 s).
  Debris (`DebrisEntity.RemoveCorpse`, 30 s) is pinned the same way.
- Not ported: `CheckValidPosition` (stuck-through-wall recovery), `SettleOnGround` /
  `DropAtRest`, parenting, hoppers, `OnParentRemoved`'s re-arm, buried items.

## Tests

`tests::metabolism` (fixture `tests::metabolism_fixture`: the damage fixture + 26139947's bandage,
syringe and large medkit): one tick and sixteen ticks in the cold reproduce corpus
2026-10-24-1's `UpdateMetabolism` (149.172 → 151.294 → 185.297 s: health, calories, hydration,
heartrate, temperature within 1e-3, with `ClimateTemperature` −4.397) and its 2.125 s send
cadence; starving (0 kcal, 0 water: −0.2302 hp a tick, then crawling); regen per the formula;
eating a large medkit. `tests::medical`: a bandage stops bleeding, heals 5, is used up (Reset,
Client_OnPreDestroyViaItemSpent); the repeat delay; the medkit's pending health heals 1.0625 a
tick; a syringe revives a crawling player (+15, pending 20); a downed player cannot bandage.
`tests::item_physics`: a drop falls (½ g t (t + dt) at 0.5 s) to the terrain and sleeps; a 4 m/s
throw lands 1.8–3.5 m ahead; an `ItemCmd` drop leaves along the view at 4 m/s.

## Replays (2026-10-24)

- `task replay` (25675327 gather): life 1 2 of 64 differ (unchanged); life 2 **5 of 139** (was
  7): the dropped cloth's pickup now matches, the bandage `UseSelf` now matches but for vanilla's
  second belt `UpdatedItemContainer` 0.38 s later (the item-temperature refresh, not modelled).
- `task replay:new N=1`: 0 of 144; `N=2 MODS=76561199362959075`: 0 of 116 (`UpdateMetabolism`
  is replay noise; session 1's meals give vanilla's exact calories/hydration/health steps:
  +15 / +5 / +3 per item).

## What the big real-client recording must contain (this stream)

On local vanilla 26139947 (`tools/tap-run.ps1`), a non-admin real client (god mode off — the
2026-10-24-2 moderator session had no calorie burn):

1. Standing still ≥ 60 s in daylight in a temperate biome, then at night or in snow: the
   `UpdateMetabolism` stream for the Climate temperature curve (with the server time, biome and
   position noted) and clothing insulation (a few pieces worn, then removed).
2. Sprinting and walking ≥ 30 s (heartrate from `estimatedSpeed2D`), swimming/standing in water
   and in rain if possible (wetness), next to a lit campfire and a furnace (TriggerTemperature /
   comfort values for W1's sources).
3. Eating and drinking several foods (raw/cooked meat, water bottle), one rotten item (negative
   health), and starving to low calories/hydration (or the admin `debug.setmetabolism`-style
   convars) until hunger/thirst damage and crawling.
4. Bleeding from an animal or bow hit, then: a bandage on self, a second bandage within 3 s, a
   syringe and a large medkit (pending health over time), and a second player using a syringe
   and a bandage on the downed recorder (revive), plus `UseOther` beyond 4 m.
5. Radiation: walking into a monument's radiation zone with and without protection (for the
   `TriggerRadiation` port).
6. Drops: `ItemCmd` drops of several items while standing, walking, looking up and down, on flat
   ground, a slope and a building floor, each picked up after it settles (≥ 3 s) — plus one
   dropped onto another stack (`OnDroppedOn` merge) and one into water; a barrel broken open.
