# Player metabolism and medical items

Part of `docs/server/METABOLISM.md` (sources, environment, dropped items).

## Metabolism

| Piece | Where |
|---|---|
| `MetabolismAttribute` (Add/Subtract/MoveTowards/HasChanged/HasGreatlyChanged, Fraction…) | `metabolism::attribute` |
| `ApplyChange`, `RefreshCalorieCapacity`, `GetCoreTemp*`: what the player's modifiers change | `metabolism::player_core` |
| The player prefab's attributes (min/max/start), `Reset`, `FindAttribute`, `UseHeart`, `Load` | `metabolism` (`Metabolism` component; values from `rsf-assets-scan --prefab assets/prefabs/player/player.prefab`) |
| `ServerUpdate` → `RunMetabolism` + `DoMetabolismDamage`, `BasePlayer.Heal` | `metabolism::update` |
| `Save` / `SaveDelta` / `GetChangedMask` / `SendChanges` (RPC `UpdateMetabolism`) | `metabolism::send` |
| `currentTemperature`, `currentComfort`, clothing cold/water protection | `metabolism::environment` |
| `radiationLevel`, `TriggerRadiation.GetRadiationForPosition`, `RadiationProtection` | `metabolism::radiation` |
| `ItemModConsume.DoAction`'s effects | `metabolism::consume` (called from `item_mod`) |
| `combat::metabolism` | the damage model's handle (bleeding, pending_health, `send_changes`), re-exports |

- Every player gets a metabolism at `RespawnAt` (`Reset` + full snapshot). Vanilla rolls calories
  and hydration (`Random.Range` over the start ranges); ours takes the start ranges' midpoints
  (112.5, 87.5), or in a replay the `start_metabolism` pin (the RespawnAt snapshot's values,
  tools/replay `plan::spawn_metabolism`).
- **Cadence (gotcha).** Vanilla's per-player update admits a player only every second
  `serverTickInterval` (GatherPlayersToUpdate pushes `lastPlayerTick` past now, then waits a full
  interval more), so it runs at 8 Hz while each call adds 1/16 s: a metabolism tick every
  2.125 s of real time, of `delta` 1.0625. Corpus `UpdateMetabolism` cadence and values confirm it.
  `update::update_metabolism` runs from the per-player
  update (`entity::admission`, docs/server/SERVER-NET.md § Per-player updates), at the player's own
  phase, after its queued snapshots and EnterGame (not on the update that enters the game).
- **Replay pin** (`metabolism::pins`, `rsf.pins` `metabolism_ticks_by_user` from vanilla's
  `PlayerMetabolism.RunMetabolism` probes, tools/replay `probe_metabolism`): the tick counts
  admitted updates, so a vanilla hitch (an update lost) or a different EnterGame frame moves it by
  125 ms steps for the rest of the life. With the pin
  a user's tick runs on the admitted update within ±62.5 ms of vanilla's, with its `delta`; one
  taken ahead of its stamp waits for it (`pins::defer` / `run_deferred`): the pinned update grid
  runs `SEND_LAG` ahead of the frame's stamps, and vanilla finalizes the ticks it received that
  frame before RunMetabolism (`estimatedSpeed2D` → heartrate target). It keeps the admission
  frame's late TOD hour (`Metabolism::frame_hour`): run on a later frame's hour, cold targets move
  a step.
- **Tick dt pin** (`pins::velocity_dt`, `rsf.pins` `velocity_dts_by_user` from vanilla's
  `BasePlayer.UpdateEstimatedVelocity` probes): `TickDeltaTime` is vanilla's frames' dts summed
  between finalizes; a capture without ClockTap `frames` leaves ours the stamps' spacing (p5–p95
  ±4 ms). A moving tick path the probe recorded takes vanilla's dt. Probes cap at ~half the calls
  (`capped`), so the rest keep ours.
- **Offline** (`metabolism::offline`, port of `OfflineMetabolism`): `InvokeRandomized(1, 1, 0.1)`
  from StartSleeping (respawn, load, disconnect) until EndSleeping; each call adds 1 s and runs
  once past 1 s (so 2 s ticks; mixed deltas where it overlaps the online update). A replay
  takes each run's recorded jitter, or runs `metabolism_ticks_by_user` instead. A disconnected player's
  RunMetabolism only refreshes calorie capacity and moves oxygen. Not ported: wear `OnCycle(1)`.
- `estimatedVelocity` is zeroed by RespawnAt and a ServerFall landing (`entity::estimated::reset`):
  a stale speed after a respawn raised heartrate and so calories/hydration.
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
- Eating adds `ItemModConsumable.modifiers` (teas, pies) to `PlayerModifiers` (`modifiers/`:
  per type/source limits incl. the player prefab's `Limits`, 1 s `server.modifiertickrate` expiry
  with the digestion time rate, RPC `UpdateModifiers` when dirty, owner/disk `Save`, sleeper
  `Load`, cleared on respawn unless `player.keepteaondeath`). Read by the gather yields
  (GATHER.md), move speed (`entity::player_move`) and comfort (`metabolism::environment`); max
  health, clotting, radiation, temperature, darts and interactions are TODO
  (`metabolism::player_core` is unwired).
- Item actions (`item_act`): `Food.Consume` (pies; attack clock, no `CanDoAction`), `BasePlayer.SV_Drink` (a fresh water item takes a uid; ocean at rest only),
  `LiquidContainer.SVDrink` (a barrel's or catcher's water, used up in its inventory),
  `BaseLiquidVessel.ThrowContents` / `SendFilling` / `FillCheck` / lidless spill (`liquid/`;
  the `WaterBall`'s flight is swept at spawn; its `DoSplash` reaches players — wetness
  `max(amount / 100, 5)`, so soaked: cold below 1 °C follows — and fireballs only
  (`liquid/splash.rs`); faced `LiquidContainer`s not found), `LiquidWeapon` water guns
  (`liquid/weapon.rs`: Start/StopFiring, PumpWater, `FireTick` repeat, `CurrentRange`, the
  fun-water splash and `Fun_Water` radius damage; pressure saved as the magazine's contents),
  `BaseMelee.CLEntityThrow`'s guard half (the boomerang throw is not ported). Milking:
  `livestock::milk`.
- `CalculateRecoveryChance` reads the real calories/hydration (and the overfed chance).
- `BaseMelee` swings `UseHeart(heartStress × 0.2)`.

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

## Tests

`tests::metabolism` (fixture `tests::metabolism_fixture`: the damage fixture + 26139947's bandage,
syringe and large medkit): one tick and sixteen ticks in the cold reproduce corpus
2026-10-24-1's `UpdateMetabolism` (149.172 → 151.294 → 185.297 s: health, calories, hydration,
heartrate, temperature within 1e-3, with `ClimateTemperature` −4.397) and its 2.125 s send
cadence; starving (0 kcal, 0 water: −0.2302 hp a tick, then crawling); regen per the formula;
eating a large medkit. `tests::medical`: a bandage stops bleeding, heals 5, is used up (Reset,
Client_OnPreDestroyViaItemSpent); the repeat delay; the medkit's pending health heals 1.0625 a
tick; a syringe revives a crawling player (+15, pending 20); a downed player cannot bandage.

## Capture wishlist (real client)

On local vanilla 26139947 (`tools/tap-run.sh`), a non-admin real client (god mode off — the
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
