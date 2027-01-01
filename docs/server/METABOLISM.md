# Metabolism, environment, dropped-item physics

`crates/rsf-server/src/metabolism/`, `crates/rsf-server/src/item_physics/`. Vanilla: build 26139947
(`out/decomp/26139947/src/Assembly-CSharp/`): PlayerMetabolism.cs, BaseMetabolism.cs,
MetabolismAttribute.cs, BasePlayer.cs (ConnectedPlayersUpdate 11104, GatherPlayersToUpdate 11070,
OnMedicalToolApplied 16703, CalculateRecoveryChance 16547), MedicalTool.cs, ItemModConsume.cs,
ItemModConsumable.cs, TriggerTemperature.cs, TriggerComfort.cs, DroppedItem.cs, Item.cs (Drop),
PlayerInventory.cs (GetDropVelocity).

- `METABOLISM-PLAYER.md` — player metabolism (attributes, cadence, replay pins, offline, regen and
  damage, eating, modifiers, item actions), medical items, their tests, the capture wishlist.
- Below: § Environment (climate temperature, TOD clock, heat/comfort sources, water, radiation),
  § Dropped items (sphere physics, replay pins, networking, impacts, merges, despawn).

## Environment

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
  timeFraction pinned"): a snapshot reads the clock after the `TOD_Time.Update` of the frame its own
  `baseEntity.time` names (`clock_ticks.engine_times`), so each sample bounds the phase by one step, as does the end save's
  dateTime in the frame of its `harborCrane.time` (`clock_ticks.tod_end`; that dateTime is then no independent check), and the middle of
  what they all allow is taken. A sample on no recorded frame is only known to two frames: then the lowest phase. Probed captures narrow that range first with `clock_ticks.tod_steps`. Vanilla's
  `PlayerInventory.UpdateContainer` temperature moves in whole ToD steps, so the steps between one
  player's consecutive inventory ticks (the change ÷ the local per-step change; pairs matched by
  0.08–0.12 s spacing and near temperature, ambiguous ones dropped) must equal the steps the clock
  takes between those frames. The log prints both ranges, or says no steps were probed. With the true fraction every frame's hour equals vanilla's TOD_Time.Update
  probe. Captures without recorded frames (older botfarm hunts) pin a
  head start instead: each sample's snapshot time (without `frame_origin` its send time on the pins' clock,
  `clock_ticks.tod_t`, 2.5 ms capture latency measured on frame captures) and its step count from the load bound the clock's
  offset; the best overlap is taken once the pins' clock starts and the frames run meanwhile are
  rerun (or skipped: `TodClock.hold`). Vanilla's end save runs a median 0.136 s after
  `save-end-<n>`, which `preroll` counts as load gap (research/gatherfarm-handover.md). That delay
  recurs at the end save, so without frames
  `save_binary` runs the live clock on by the same skipped span (`TodClock.save_lead`,
  `tod_phase::led`); end dateTime then equals the unpinned clock's. RunMetabolism and InventoryUpdate read the hour after the current frame's TOD step
  (`tod::late_hour`; one 1/30 s step ≈ 33 ulps of temperature otherwise). A capture's recorded
  InventoryUpdate runs (ClockTap `inventory`, `Time.time`) are due on the recorded frames' clock
  (`frames::vanilla_now`), not the sim clock (`entity::inventory_tick`), and read the hour of their own frame
  (`tod_frame::hour_in_frame`), also when a step of ours has already moved the clock past it. So does a run known only by
  its send (`inventory_ticks_by_user`): its frame is the last clock record's before the send (`inventory_frames_by_user`). The biome blend is Mono's
  wide `Mathf.Lerp` (`lerp_exact`); the curve is UnityPlayer's segment cache as disassembled
  (`rsf_farm::curve`), wrap mode Loop (`evaluate_loop`; the bake drops the mode): exact on the
  truth `curves` oracle (staged out/truth-stage/gf22/curves, oracle only, nothing reads it) except
  hours within 3 ulps below Arid/Jungle's first key (1–3 ulps). `EnvSync.Save` writes the clock replayed to the save's frame (`tod::save_binary`). Without the file, the EnvSync or the biome map:
  15 °C, vanilla's uninitialised value. The `ClimateTemperature` resource overrides it (tests).
  A cold bot stops regenerating and sending `UpdateMetabolism` as vanilla's does. The weather
  (random per `Climate` seed) does not enter the temperature, so nothing is pinned. Rain/snow/fog
  for wetness: docs/server/WEATHER.md.
- **Heat and comfort sources**: an entity with a `TemperatureTrigger { temperature, trigger_size,
  min_size, offset, on }` (TriggerTemperature, non-sunlight) or `ComfortTrigger { trigger_size,
  base_comfort, min_comfort_range, offset, on }` (TriggerComfort) next to its `Transform`.
  Campfires/furnaces (W1) attach them with their prefab's trigger values and flip `on` with the
  fire. Overlap = within `trigger_size + 0.5` (the player capsule); triggers fold in entity order.
- **Water**: `environment::water_factor` = `BasePlayer.GetUnmountedWaterFactor` against the
  ocean at rest (level 0, no waves or water volumes; terrain from `WorldInfo.height`): wetness
  jumps to it while in the sea, `AirFactor` 0 when fully under. Bots respawn on beaches knee-deep,
  so their wet cores go cold within ticks.
- Radiation zones (`metabolism::radiation`): monument `TriggerRadiation` volumes from truth
  radiation.<size>.<seed>.json (2000/2026: water treatment, radtown_small_3, satellite dish,
  sphere tank, underwater lab modules), placed at each `.map` record of that monument;
  `radiationLevel` = max `GetRadiationForPosition` at the player's position with
  `RadiationProtection`. Not modelled: monuments absent from that world, entity-carried
  triggers (cargo ship/harbor containers by `dressingVariant`, oil rig, satellite remains,
  `PuzzleReset` two-tier zones), `IgnoreAboveGroundPlayers` (treated as above ground), the
  `Radiation` modifier.
- Not modelled: waves and water volumes, modifiers' metabolism effects,
  god mode, safe zones, game modes, workbench flags (`craft::workbench` sets those), clothing
  move-speed reduction in `GetMaxSpeed` (`metabolism::update` `MAX_SPEED`).

## Dropped items

Deviation: vanilla adds a Rigidbody to every `DroppedItem` (drag 0.1, angular drag 0.1, continuous
speculative collisions, `sleepThreshold` max(0.05, `physics.sleepthreshold`)) and PhysX moves it.
Its network group is generic_world.prefab's `networkRange` Small (16 m cells, ±128 m view), not
Medium: with Medium, players 130–250 m away saw drops vanilla never sent them. We have no
rigid-body sim (PhysX bodies: § Dropped items with PhysX), so:

- An `ItemBody` (velocity, radius, drag) on the world item, stepped at a fixed 0.0625 s (`FIXED_DT`)
  by `step_bodies`, at most 50 steps a frame: Unity's physics phase, right after the frame's FixedUpdates
  (lockstep: before the messages and player positions). Its position tick runs with the late invokes.
- `integrate::step` (pure, reusable for W2's arrows/throwables): semi-implicit Euler gravity
  (−9.81), PhysX linear damping `v /= 1 + dt·drag`, a sphere sweep (`PhysicsWorld::spherecast`,
  mask 1218511105 = `DroppedItem.SettleOnGround`'s) that stops a 1 cm skin short of the first
  hit, the contact's inward normal velocity removed (no restitution) and Coulomb friction 0.6
  (the default PhysicMaterial) on the tangential rest from that normal impulse; the rest of the
  step then moves on with that velocity (up to 3 sweeps; a sweep starting in contact first steps
  1 skin off the surface), so a body slides down slopes steeper than tan⁻¹ 0.6 instead of sticking
  where it first touched. A terrain-height floor catches what the sweep misses (the
  heightfield has no thickness), not a body that starts a step wholly under the surface (a
  corpse 31 m under the terrain falls on in vanilla);
  inside a `TerrainCollisionTrigger` volume
  (`PhysicsWorld::terrain_ignored`, docs/physics/PHYSICS.md) neither the terrain nor the floor
  holds it.
- The body is a sphere (`item_physics::Shape`) over its colliders' joint bounds at an unrotated
  pose: half their height, centred at their centre's height (`world_model::sphere_of`). A dropped
  item's colliders are its world model's (worldmodels.bin): `Item.GetWorldModel`, else
  generic_world.prefab's `itemModel`, the burlap sack (entities.json; `world_model::item_model`);
  `SettleOnGround` puts the pivot the sphere's bottom depth above the ground. A model without
  colliders (rockingchair3's) touches nothing and falls until the bounds kill it. A dropped bag's
  (item_drop/item_drop_backpack) are its own prefab's, with its root Rigidbody's drag
  (`drop_container::bag`). A player corpse's is r 0.14, drag 0.5, launched at the mean
  (0, 1, 0) of `BaseCorpse.SetupRigidBody`'s draws, its pose sent every 0.05 s on `Time.time`.
  No rotation, rolling or tumbling, no water
  drag/buoyancy, no waking once asleep (a body sleeps after 0.4 s in contact below the 0.05
  energy threshold and loses its `ItemBody`).
- **Poses pinned in a replay** (`track`, tools/replay `item_tracks.rs`, `rsf.pins`
  `item_tracks`): a dropped item's, bag's, player or animal corpse's recorded poses (spawn snapshot, then
  each `EntityPosition`, deduplicated by its stamp across the replayed clients) replace the
  sphere: a fresh item claims the track of its `impacts` uid, a fresh bag/corpse the recorded
  spawn of its prefab (≤ 1 m, ±1 s), a saved one its uid; it loses its `ItemBody`, takes each pose
  when due (rotation included) and its position tick sends them. Left: a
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
  `RandTap` sites), else left out (its mean; no RNG draw). How far all this
  lands from vanilla: docs/physics/ORACLE.md § Dropped bodies.
- **Networking** (`net_position`): `DroppedItem` has `syncPosition`, so `ServerInit` starts
  `InvokeRandomized(NetworkPositionTick, 0.1, 0.095, 0.005)`; each run while the transform
  changed (ours: an `ItemBody` stepped since the last run, as PhysX writes an awake body's pose
  back), plus six more after it stops (`ticksSinceStopped`), is `TransformChanged`: the 5 s
  `UpdateNetworkGroup` (`entity::regroup`) and an `EntityPosition` stamped with `Time.fixedTime`
  (`GetNetworkTime`; the rigidbody is never kinematic unparented, so `ShouldUpdateNetworkPosition`
  holds). The ±0.005 s draw is left out (its mean). M5 capture: first position 0.1 s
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
  first two fixed-step positions and prints both paths and both impact lists: free flight
  matches to centimetres and the first landing to one fixed step; after it,
  on the rock slope below the M5 base (8876, 8904, 8912) our sphere stops within ~0.5 m where the
  box tumbles on 1–2 m; 8638/8822 land on the player's base, which the static world lacks.
- Despawn (`world_item::start_despawn`, every `DroppedItem` ServerInit, a loaded one's too: the
  timer is not saved, so a load restarts it): `IdleDestroy` after
  `Item.GetDespawnDuration` — `server.itemdespawn_quick` 30 s for `quickDespawn` items (torches,
  maps), else min(max(despawnMultiplier, contents' sum), 24) × 300 s, the multiplier from
  `despawnRarity`/`rarity` (`truth::rarity`). A replay pins the timer to vanilla's observed
  lifetime when that is longer (`stream_pins` `despawns`, docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)): vanilla's Invoke
  clock falls behind wall time in hitches (M5: a torch and two debris lived 32.0 s).
  Debris (`DebrisEntity.RemoveCorpse`, 30 s) is pinned the same way.
- `DropAtRest` (`world_item::drop_at_rest`; only `Chicken.SpawnEgg` calls it): `SettleOnGround`
  traces 0.5 m up → 4.5 m down (`MASK`) and rests the item on the hit, kinematic (no position
  ticks), its pose sent at once. The pivot's height above the hit is the world model's
  `bounds.min` depth, not in the truth dump: ours uses the sphere's radius; a replay's eggs carry
  vanilla's rest pose (an egg's is 0.054 m above the terrain, hunt-5).
- An item through the ground or a wall goes back to its last good pose (`item_physics::valid_position`,
  docs/server/PHYSX.md § Through the ground).
- Not ported: that check for a parented item, parenting, hoppers,
  `OnParentRemoved`'s re-arm, buried items.
- Tests: `tests::item_physics`: a drop falls (½ g t (t + dt) at 0.5 s) to the terrain and sleeps;
  a 4 m/s throw lands 1.8–3.5 m ahead; an `ItemCmd` drop leaves along the view at 4 m/s; a falling
  item's `EntityPosition`s start 0.1 s after the drop, every 0.095 s on `fixedTime`, six still
  ones after it rests, then none.

## Dropped items with PhysX (`item_physics::physx`, `rsf.physx 1`, cargo feature `physx`)

A live server's default: fresh dropped items as PhysX 4.1.2 bodies in place of the sphere; see
docs/server/PHYSX.md § The switch.
