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
  2.125 s of real time, of `delta` 1.0625. Corpus `UpdateMetabolism` cadence and values confirm it
  (2026-10-19 and both 2026-10-24 sessions). `update::update_metabolism` runs from the per-player
  update (`entity::admission`, docs/server/SERVER-NET.md § Per-player updates), at the player's own
  phase, after its queued snapshots and EnterGame (not on the update that enters the game).
- **Replay pin** (`metabolism::pins`, `rsf.pins` `metabolism_ticks_by_user` from vanilla's
  `PlayerMetabolism.RunMetabolism` probes, tools/replay `probe_metabolism`): the tick counts
  admitted updates, so a vanilla hitch (an update lost) or a different EnterGame frame moves it by
  125 ms steps for the rest of the life — hunt-3: most players ±1 update off, some 5. With the pin
  a user's tick runs on the admitted update within ±62.5 ms of vanilla's, with its `delta`; one
  taken ahead of its stamp waits for it (`pins::defer` / `run_deferred`): the pinned update grid
  runs `SEND_LAG` ahead of the frame's stamps, and vanilla finalizes the ticks it received that
  frame before RunMetabolism (`estimatedSpeed2D` → heartrate target; combat3-metabolism-s2
  31.6 s: ours read the previous tick). It keeps the admission frame's late TOD hour
  (`Metabolism::frame_hour`): run on a later frame's hour, 7 of 108 cold targets moved a step.
- **Tick dt pin** (`pins::velocity_dt`, `rsf.pins` `velocity_dts_by_user` from vanilla's
  `BasePlayer.UpdateEstimatedVelocity` probes): `TickDeltaTime` is vanilla's frames' dts summed
  between finalizes; a capture without ClockTap `frames` leaves ours the stamps' spacing (p5–p95
  ±4 ms on combat3-metabolism-s2, finalize stamps equal within 0.3 ms). A moving tick path the
  probe recorded takes vanilla's dt. Probes cap at ~half the calls (`capped`), so the rest keep
  ours. combat3-metabolism-s2 with both: heartrate targets equal 84 → 94 of 108, all heartrate-rate
  MoveTowards 193 → 203 of 217, temperature targets 94 → 96; the rest have capped vanilla probes.
- **Offline** (`metabolism::offline`, port of `OfflineMetabolism`): `InvokeRandomized(1, 1, 0.1)`
  from StartSleeping (respawn, load, disconnect) until EndSleeping; each call adds 1 s and runs
  once past 1 s (so 2 s ticks; mixed deltas where it overlaps the online update). The jitter is
  its mean; a replay runs `metabolism_ticks_by_user` instead. A disconnected player's
  RunMetabolism only refreshes calorie capacity and moves oxygen. Not ported: wear `OnCycle(1)`.
- `estimatedVelocity` is zeroed by RespawnAt and a ServerFall landing (`entity::estimated::reset`):
  a stale speed after a respawn raised heartrate and so calories/hydration (hunt-13 s30).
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
  `Load`, cleared on respawn unless `player.keepteaondeath`). Only the gather yields read them
  so far (GATHER.md); max health, move speed, clotting, radiation, comfort, temperature, darts and
  interactions are TODO.
- Item actions (`item_act`): `Food.Consume` (pies; attack clock, no `CanDoAction`), `BasePlayer.SV_Drink` (a fresh water item takes a uid; ocean at rest only),
  `LiquidContainer.SVDrink` (a barrel's or catcher's water, used up in its inventory),
  `BaseLiquidVessel.ThrowContents` / `SendFilling` / `FillCheck` / lidless spill (`liquid/`;
  the `WaterBall`'s flight is swept at spawn; its `DoSplash` reaches players — wetness
  `max(amount / 100, 5)`, so soaked: cold below 1 °C follows — and fireballs only
  (`liquid/splash.rs`); faced `LiquidContainer`s not found), `LiquidWeapon` water guns
  (`liquid/weapon.rs`: Start/StopFiring, PumpWater, `FireTick` repeat, `CurrentRange`, the
  fun-water splash and `Fun_Water` radius damage; pressure saved as the magazine's contents),
  `BaseMelee.CLEntityThrow`'s guard half (the boomerang throw is not ported). `Cow.MilkCow` is
  not ported: in the windows only the AI's reaction (`OnGrabbedBy`) is observable.
- `CalculateRecoveryChance` now reads the real calories/hydration (and the overfed chance).
- `BaseMelee` swings `UseHeart(heartStress × 0.2)`.

### Environment (seams)

- `Climate.GetTemperature` (`metabolism::climate`): the strongest biome's
  `ClimateParameters.Temperature` curve at the TOD hour, lerped toward the second biome's by that
  biome's weight (`FindBlendParameters(Vector3)`; no sun zenith, no weather, no height). Curves:
  `out/climate/<build>/climate.json` from `placebake --bundles <server>/Bundles --climate --out
  FILE` (the server bundles carry "BuildPlayer-AssetScene-world"'s Climate); `+rsf.climate <path>`
  points ours at another bake (default `config::DEFAULT_CLIMATE`). Hour: `metabolism::tod`,
  a port of `TOD_Time.Update` from the restored EnvSync's `environment.dateTime` (one call per
  vanilla frame dt: whole 1/30 s steps of `1440 / env.daylength` s through `ApplyTimeCurve`, Mono's
  millisecond-rounded `AddHours`, the `Cycle.DateTime` Hour round trip; curve = climate.json
  `tod_time`). `TOD_Time.timeFraction` (the carried sub-step) is not saved: replays pin it from
  ClockTap `tod_frac` (recorded at each disk save's `EnvSync.Save`, keyed by the saved dateTime),
  else from vanilla's networked dateTime samples (`clock_ticks.tod`, `tod_phase.rs`, logs "TOD
  timeFraction pinned"): the lowest phase they all allow (often a wide range: repro-gf20 r1 allows
  60..=255 of 256, true 163; the range's middle measured worse on 4 of 6 entries). With the true
  fraction every frame's hour equals vanilla's TOD_Time.Update probe (14k frames). Captures without recorded frames (older botfarm hunts, ~75 temperature entries) pin a
  head start instead: each sample's send time on the pins' clock (`clock_ticks.tod_t`, 2.5 ms
  capture latency measured on frame captures) and its step count from the load bound the clock's
  offset; the best overlap is taken once the pins' clock starts and the frames run meanwhile are
  rerun (or skipped: `TodClock.hold`). Fits agree on 17–26 of 17–26 samples; offsets −0.04…−0.12 s
  (vanilla's end save runs a median 0.136 s after `save-end-<n>`, which `preroll` counts as load
  gap: research/gatherfarm-handover.md). That delay recurs at the end save, so without frames
  `save_binary` runs the live clock on by the same skipped span (`TodClock.save_lead`,
  `tod_phase::led`); end dateTime then equals the unpinned clock's. RunMetabolism and InventoryUpdate read the hour after the current frame's TOD step
  (`tod::late_hour`; one 1/30 s step ≈ 33 ulps of temperature otherwise). A capture's recorded
  InventoryUpdate runs (ClockTap `inventory`, `Time.time`) are due on the recorded frames' clock
  (`frames::vanilla_now`), not the sim clock (`entity::inventory_tick`). The biome blend is Mono's
  wide `Mathf.Lerp` (`lerp_exact`); the curve is UnityPlayer's segment cache as disassembled
  (`rsf_farm::curve`), wrap mode Loop (`evaluate_loop`; the bake drops the mode): exact on the
  truth `curves` oracle (staged out/truth-stage/gf22/curves, oracle only, nothing reads it) except
  hours within 3 ulps below Arid/Jungle's first key (1–3 ulps); 328/329 probed reads exact, the
  other is a different TOD frame. `EnvSync.Save` writes the clock replayed to the save's frame (`tod::save_binary`). Without the file, the EnvSync or the biome map:
  15 °C, vanilla's uninitialised value. The `ClimateTemperature` resource overrides it (tests).
  batch-3 s5 (10:04, arid/temperate beach): 25.7 °C; core temperatures now follow vanilla's
  (rsfbot0 26.96 vs 27.11), and a cold bot stops regenerating and sending `UpdateMetabolism` as
  vanilla's does (vanilla 11 connections with updates, ours 11; 14 at 15 °C). The weather (random
  per `Climate` seed) does not enter the temperature, so nothing is pinned. Rain/snow/fog for
  wetness: docs/server/WEATHER.md.
- **Heat and comfort sources**: an entity with a `TemperatureTrigger { temperature, trigger_size,
  min_size, offset, on }` (TriggerTemperature, non-sunlight) or `ComfortTrigger { trigger_size,
  base_comfort, min_comfort_range, offset, on }` (TriggerComfort) next to its `Transform`.
  Campfires/furnaces (W1) attach them with their prefab's trigger values and flip `on` with the
  fire. Overlap = within `trigger_size + 0.5` (the player capsule); triggers fold in entity order.
- **Water**: `environment::water_factor` = `BasePlayer.GetUnmountedWaterFactor` against the
  ocean at rest (level 0, no waves or water volumes; terrain from `WorldInfo.height`): wetness
  jumps to it while in the sea, `AirFactor` 0 when fully under. Bots respawn on beaches knee-deep,
  so their wet cores go cold within ticks (batch-2).
- Radiation zones (`metabolism::radiation`): monument `TriggerRadiation` volumes from truth
  radiation.json (dumped on bigmap 2026/2000: water treatment, radtown_small_3, satellite dish,
  sphere tank, underwater lab modules), placed at each `.map` record of that monument;
  `radiationLevel` = max `GetRadiationForPosition` at the player's position with
  `RadiationProtection`. Not modelled: monuments absent from that world, entity-carried
  triggers (cargo ship/harbor containers by `dressingVariant`, oil rig, satellite remains,
  `PuzzleReset` two-tier zones), `IgnoreAboveGroundPlayers` (treated as above ground), the
  `Radiation` modifier.
- Not modelled: rain/snow, waves and water volumes, modifiers' metabolism effects,
  god mode, safe zones, game modes, workbench flags (`craft::workbench` sets those), clothing
  move-speed reduction in `GetMaxSpeed`.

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
Its network group is generic_world.prefab's `networkRange` Small (16 m cells, ±128 m view), not
Medium: with Medium, players 130–250 m away saw drops vanilla never sent them (batch-2: ~3,200
extra `position generic_world`). We have no rigid-body sim, so:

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
  heightfield has no thickness), not a body that starts a step wholly under the surface (hunt-11
  s28: a corpse of a player killed at the origin, 31 m under the terrain, falls on in vanilla);
  inside a `TerrainCollisionTrigger` volume
  (`PhysicsWorld::terrain_ignored`, docs/physics/PHYSICS.md) neither the terrain nor the floor
  holds it.
- The body is a sphere of radius 0.1 (generic_world.prefab's bounds extent) centred on the
  transform (`item_physics::Shape`; a player corpse's is r 0.14, drag 0.5, launched at the mean
  (0, 1, 0) of `BaseCorpse.SetupRigidBody`'s draws, its pose sent every 0.05 s on `Time.time`; a
  dropped bag's (item_drop/item_drop_backpack) r 0.304 centred 0.257 above its pivot, the
  prefab bounds); no rotation, rolling or tumbling, no water
  drag/buoyancy, no waking once asleep (a body sleeps after 0.4 s in contact below the 0.05
  energy threshold and loses its `ItemBody`).
- **Poses pinned in a replay** (`track`, tools/replay `item_tracks.rs`, `rsf.pins`
  `item_tracks`): a dropped item's, bag's, player or animal corpse's recorded poses (spawn snapshot, then
  each `EntityPosition`, deduplicated by its stamp across the replayed clients) replace the
  sphere: a fresh item claims the track of its `impacts` uid, a fresh bag/corpse the recorded
  spawn of its prefab (≤ 1 m, ±1 s), a saved one its uid; it loses its `ItemBody`, takes each pose
  when due (rotation included) and its position tick sends them. hunt-8: 243/246 differing
  dropped items were seen by a bot, and 233 of those ended on their last recorded pose. Left: a
  body still creeping after its last tick (≤ 1e-4 m), and saved bags that vanilla's rigidbody
  moved where no bot saw them (no PhysX solver to port: rotation, contact manifolds, sleeping).
- A loaded item (`persist::rehydrate::world_item`) starts asleep: no `ItemBody`, only its
  position tick. Vanilla's re-woken rigidbody stays within millimetres of the saved pose (botfarm
  hunt-2 end saves), while the sphere settled it to its own rest height, up to 1.5 m off where a
  terrain trigger hides the ground.
- Velocities: `ItemCmd` drop = `PlayerInventory.GetDropVelocity` (view forward turned by the
  client's angle, × 4), `GiveItem`/craft overflow = `BasePlayer.GetDropVelocity` (forward × 4),
  the death drop = `BasePlayer.Die`'s `(x, 0.2, z).normalized × 3` from its two draws, loot
  (`DropUtil.DropItems`) from rest; vanilla's `Vector3Ex.Range(-0.5, 0.5)` noise is drawn when a
  replay recorded `PlayerInventory.GetDropVelocity` / `BasePlayer.GetDropVelocity` (tap
  `RandTap` sites since 2026-11-04), else left out (its mean; no RNG draw). How far all this
  lands from vanilla: docs/physics/PHYSICS.md § Dropped bodies.
- **Networking** (`net_position`): `DroppedItem` has `syncPosition`, so `ServerInit` starts
  `InvokeRandomized(NetworkPositionTick, 0.1, 0.095, 0.005)`; each run while the transform
  changed (ours: an `ItemBody` stepped since the last run, as PhysX writes an awake body's pose
  back), plus six more after it stops (`ticksSinceStopped`), is `TransformChanged`: the 5 s
  `UpdateNetworkGroup` (`entity::regroup`) and an `EntityPosition` stamped with `Time.fixedTime`
  (`GetNetworkTime`; the rigidbody is never kinematic unparented, so `ShouldUpdateNetworkPosition`
  holds). The ±0.005 s draw is left out (its mean). 2026-10-27 M5 capture: first position 0.1 s
  after the spawn, then every ~0.095 s — ours the same; vanilla's keep going while a box world
  model tumbles, jitters awake or is woken by a pile shifting (8785: 1.9 s at rest; 8795 woke
  45 s later), ours stop six ticks after the sphere sleeps. The replay counts each fresh dropped
  item's first position (`position generic_world`, docs/net/replay/HOW-IT-WORKS.md § How it works (Diff)).
- **Impacts** (`effects`): `PhysicsEffects.OnCollisionEnter` ported (enableDelay 0.1,
  minTimeBetweenEffects 0.25, minDistBetweenEffects 0.1, `|relativeVelocity| × 0.055 ×
  hardnessScale` > 0.02 as the argument; its lowMed/medHard thresholds only pick the client's
  sound). Our sphere gives each item its first landing at vanilla's time, but not what follows:
  in vanilla a box world model landing on a corner tumbles and lifts off (a second, weaker impact
  0.1–0.2 s later: M5 8638, 8640, 8822), bounces down rock faces (8876: 7 impacts in 1.7 s), and
  items dropped onto each other collide pairwise (both bodies signal the same magnitude: 8904/8905,
  8906/8907) and wake when the pile shifts or their support is destroyed (8795 fell 45 s after
  landing when the C4 removed the box under it). PhysX's default material has bounciness 0, so
  `bounceThreshold` never applies: none of this is restitution, it is rotation, contact geometry
  and item-item contacts — a rigid-body solver, not tunable on a sphere. **Pinned instead**: a
  replay's `impacts` (`stream_pins`, tools/replay `impacts.rs`) lists every fresh `generic_world`
  (or any entity that signalled) with its spawn and its `PhysImpact` signals; `launch` matches
  ours by prefab, ±0.5 s and ≤ 1 m (nearest in time) and gives the item `PinnedImpacts`, which
  sends the recorded arguments at their recorded times for the item's whole life in place of our
  contacts'. Unmatched or unpinned items keep `PhysicsEffects`.
- **Merges** (`merge`): `DroppedItem.OnCollision` → `OnDroppedOn` ported. A body whose item
  stacks (`MaxStackable() > 1`) touching another world item (centres within the two radii +
  1 cm, nearest first, every fixed step it moves) offers itself to it; the one hit takes it when
  `Item.CanStack` holds and the sum is ≤ its `stackable` and ≠ 0: the lander is destroyed
  (`DestroyItem` + `Kill`), ownership migrated, the stack's amount summed, its `UpdateItem` sent
  0.1 s later (`MarkDirty` → `DoItemNetworking`), its `IdleDestroy` restarted with the new
  amount's duration and `stack.world.fx` played on it. There is no merge cooldown in 26139947.
  A sum that crosses a `worldModelOverrides` size (`GetWorldModelIndex`; only the 11 boxed
  ammo types: half box at 33/17/9, full at 65/33/17) re-drops the stack: `Item.Drop(position,
  zero, rotation)` kills it and the same item comes back as a fresh DroppedItem (new uid, the
  new world model) at rest in its pose. Not ported: `NeverCombine` (set only by
  `BaseDiggableEntity`, unported), `DropReason` (read only by analytics). With `+rsf.physx 1`
  PhysX's touch-found pairs drive merges (docs/server/PHYSX.md). **Pinned in a replay**: which item touches which is PhysX's (a spill of 30 items
  onto one spot merges in vanilla's contact order), so with a pinned world
  (`populate::pinned::active`) contacts merge nothing and the recording's `merges`
  (`stream_pins`, tools/replay `merges.rs`) apply at their time: each names vanilla's uids — a
  fresh one is the `impacts` body ours matched at launch (`PinnedBody`), a saved one keeps its
  uid — and waits up to 0.5 s for its items (ours may drop a frame later); unmatched ones are
  logged and dropped. A spill's items (`ItemCrafter.CancelTask`'s refund overflow: dropped at
  `dropPosition + Random.value × down + insideUnitSphere`, ported over `rand` site
  `ItemCrafter.CancelTask`, unrecorded in the captures) land up to 2 m from the drop point, so
  `impacts` matching ranks: within 1 m holding the same `itemid`, then within 4 m holding it (a
  spill's: ours then starts at vanilla's spawn), then within 1 m holding another (an inventory
  drift); within a rank the earliest of a burst first.
- Trajectory oracle: `capdiff items <tap.jsonl> --session last [--ids A,B]` prints each impacting
  entity's snapshots, positions and signals; `tests::item_physics_vanilla::m5_item_trajectories`
  (ignored, needs the M5 corpus and the 26139947 world) integrates our sphere from vanilla's
  first two fixed-step positions and prints both paths and both impact lists. Its 2026-10-28
  result: free flight matches to centimetres and the first landing to one fixed step; after it,
  on the rock slope below the M5 base (8876, 8904, 8912) our sphere stops within ~0.5 m where the
  box tumbles on 1–2 m; 8638/8822 land on the player's base, which the static world lacks.
- Oracle: the 2026-10-19 life-2 cloth drop (thrown at 4 m/s along yaw 196°, pitch 11° from
  (−171.6, 28.0, 53.2)) now lands within `IsVisible(3)` of where vanilla's player picked it up
  2 s later — the pickup that failed with the item hanging at eye height matches.
- Despawn (`world_item::start_despawn`, every `DroppedItem` ServerInit, a loaded one's too: the
  timer is not saved, so a load restarts it): `IdleDestroy` after
  `Item.GetDespawnDuration` — `server.itemdespawn_quick` 30 s for `quickDespawn` items (torches,
  maps), else min(max(despawnMultiplier, contents' sum), 24) × 300 s, the multiplier from
  `despawnRarity`/`rarity` (`truth::rarity`). A replay pins the timer to vanilla's observed
  lifetime when that is longer (`stream_pins` `despawns`, docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)): vanilla's Invoke
  clock falls behind wall time in hitches (2026-10-27 M5: a torch and two debris lived 32.0 s).
  Debris (`DebrisEntity.RemoveCorpse`, 30 s) is pinned the same way.
- `DropAtRest` (`world_item::drop_at_rest`; only `Chicken.SpawnEgg` calls it): `SettleOnGround`
  traces 0.5 m up → 4.5 m down (`MASK`) and rests the item on the hit, kinematic (no position
  ticks), its pose sent at once. The pivot's height above the hit is the world model's
  `bounds.min` depth, not in the truth dump: ours uses the sphere's radius; a replay's eggs carry
  vanilla's rest pose (an egg's is 0.054 m above the terrain, hunt-5).
- Not ported: `CheckValidPosition` (stuck-through-wall recovery), parenting, hoppers,
  `OnParentRemoved`'s re-arm, buried items.

## Dropped items with PhysX (`item_physics::physx`, `+rsf.physx 1`, cargo feature `physx`)

Off by default: fresh dropped items as PhysX 4.1.2 bodies in place of the sphere; see
docs/server/PHYSX.md.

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
throw lands 1.8–3.5 m ahead; an `ItemCmd` drop leaves along the view at 4 m/s; a falling item's
`EntityPosition`s start 0.1 s after the drop, every 0.095 s on `fixedTime`, six still ones after
it rests, then none.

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
