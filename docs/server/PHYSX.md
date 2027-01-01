# Bodies with PhysX (`item_physics::physx`, `rsf.physx`, cargo feature `physx`)

## The switch

| setting | 1 means | live server | replays | det runs |
|---|---|---|---|---|
| `rsf.physx` | dropped items, corpses, vehicles and boats are PhysX bodies | 1 | 0 | 1 |
| `rsf.physx.rides` (needs `rsf.physx`) | helicopters, snowmobiles and horses too | 1 | 0 | 0 |
| `rsf.physx.thrown` (matters with `rsf.physx 0`) | thrown explosives and recorders are the scene's only bodies (`physx::thrown_only`) | 1 | 0 | 0 |

- A live server is the `rsf-server` binary built with the feature: `config::boot` sets the three under its cfg files and its
  command line. Off: `rsf.physx 0` in `server.cfg`, or `+rsf.physx 0`. `ServerConfig::from_args` alone (tests, tools, bots) has
  all three at 0, and tools/replay names its values itself (`server.rs`, `det/run.rs`).
- Built without the feature, with `+rsf.colliders none` or where PhysX can't make a scene, the server logs why and starts as with
  all three at 0 (`item_physics::live_physx`). A missing truth `layers.json` or collider library stops the start, PhysX or not.
- A save doesn't know the switch: made with either, it loads with the other, every entity where it stood. Speeds aren't saved. With
  PhysX off a vehicle saved in the air stays there; with it on again it falls.
- The scene is built at server start (0.7 s and 0.08 GB on a 2000 map). With `rsf.physx` it enters the world at the first fixed
  step (`physx::prepared`). With thrown bodies alone, while none of them moves, a fixed step only asks the entities a sleeping
  body touches whether they are still in place (`physx::resting`), and steps when one isn't.

tools/replay always builds rsf-server with the feature (its Cargo.toml),
so one replay binary serves plain runs (flag off: byte-identical to a featureless build on all 300
regress entries, 2026-12-11) and det runs (`+rsf.physx 1`; tools/det-build.sh just copies it). The
feature needs `out/physx/src` (`tools/physx-fetch.sh`); rsf-server alone (`-p rsf-server`, `task m1`)
still builds without it. rsf-physx is excluded from the workspace. The C++ PhysX core compiles once
per OUT_DIR (~1 min; each new worktree's build-dir pays it once); after that, a shim change rebuilds
only the shim. Tests' PhysX branches: `RSF_TEST_PHYSX=1` with the feature (`event_world_cases.rs`).

One PxFoundation and PxPhysics per process, shared by all live `rsf_physx::World`s (`cpp/process.cpp`); each has its
own scene, cooker, actors and meshes, so Worlds run side by side (`tests/worlds_side_by_side.rs`). The scene's
layer matrix is truth `layers.json` (`truth::layers`).

Modular cars join the same scene with a PxVehicleNoDrive (`physx::cars`): research/vehicles/wheelcollider.md
§ Wiring.

With the flag on, these are PhysX 4.1.2 bodies instead of the sphere
(docs/server/METABOLISM.md § Dropped items), with vanilla's Rigidbody and colliders (`kinds`):
- a `WorldItem` launch: `DroppedItem.SetupRigidbody` over the item's world model, layer 31;
- a `DroppedItemContainer` (bag): the prefab's Rigidbody (mass 1, damping 1/3, ContinuousDynamic)
  over its library colliders;
- a `BaseCorpse` with a `corpses.json` box: `SetupRigidBody`'s box, mass 10, damping 0.5/0.5,
  launched with its `Vector3Ex.Range` draws (`velocity::corpse_launch`; their means, `(0, 1, 0)`
  and no spin, when the capture lacks the site). A player's corpse turns to `eyes.bodyRotation`;
- a `ServerGib` piece (`item_physics::gib`, `Kind::Gib`): its gib source renderer's mesh, convex,
  Discrete, damping 0.1/0.1, Default layer; one `CreateGibs` call's pieces ignore each other (an
  ignore group above the layer bits of the shape's filter word). The pieces are worldmodels.bin
  entries keyed by the `servergibs_*` prefab, part index = piece index (`rsf-physics bake
  --gib-sources`). Thin pieces tunnel through the heightfield as vanilla's do (PCM, no CCD) and
  die below −500 (`ValidBounds` in their position tick): docs/server/HELI.md § Physics.

- a `FireBall` (`Kind::FireBall`): the prefab's library box, mass 0.1, damping 0/0.05,
  ContinuousDynamic; the Bradley crew check runs it under the feature (research/npc-handover.md
  § fix-npc29). A heli's / Bradley's flung wreck fireball ignores that wreck's gibs (`OnKilled`'s
  `IgnoreCollision`; `gib::IgnoresGibs`, filter word1 = the ignored group): without it two heli
  gibs rest on fireballs that vanilla's fall through (heli main 2072/2366, fix-events34).

- a thrown `TimedExplosive` (`Kind::Thrown`, `thrown`): explosives.json's Rigidbody (mass, drags,
  ContinuousDynamic, `m_Constraints`: a frozen rotation axis, as the survey charge's, is zero inertia about it and a
  renormalised pose after every mass update and step: rsf-physx `cpp/constraints.cpp`) over the
  prefab's library colliders, launched at `DoThrowImpl`; `SetMotionEnabled(false)` (`DoStick`, a
  contact explosion) takes it out of the scene, `UnStick` puts a fresh one in at rest without
  constraints. Its shapes report touches (filter word2 bit 0, statics included,
  `rsf_physx::reports`): each calls `TimedExplosive.OnCollision` with the hit entity
  (`entity_actors::owner`), the first contact point and PhysX's normal turned out of the other
  shape. `flight::tick` sends its pose as `NetworkPositionTick` does; `Client_BodyVelocity`
  carries PhysX's velocities. A replay's `thrown_bodies` pins are only a reference: `physx-rest
  … vanilla thrown` at its sleep. Open: interpolation, a hit car or body's collider, two fixed
  steps in one frame (TODO(exact) in `physx/thrown.rs`).

- a dry boat (`Kind::Boat`, `boat`): `BaseBoat.ServerInit` makes a fresh unparented boat's
  Rigidbody non-kinematic; out of the water (`WaterFactor` 0) it is components.json's Rigidbody
  (mass, drags, sleep threshold, collision mode) over the prefab's library
  colliders, `centerOfMass` from fieldposes.json. Its `syncPosition` tick runs once per fixed step.
  Its children's actors are released (`entity_actors`); a boat parented later loses its body. A
  replay's boat with a recorded track follows it; a push is `physx::push`;
  `physx-boat-rest` logs the rest against the unclaimed track nearest. Its direct children's library
  colliders are its shapes too. A booted save's boats join awake at the
  first step, afloat or not (`boat::adopt_loaded`), and drift with the shore's flow (`world::water_flow`) until
  `Buoyancy.CheckSleepState`. Open (`physx/boat.rs`): a boat spawned in water or a running server's saved one
  stays kinematic; a ship's escape boat joins when let go (`vehicle/engine/rhib_release.rs`); the seats' MeshColliders (rhibdriver, smallboatpassenger) aren't in the library;
  no player actors, so a boat spawned on players doesn't get pushed off them (thrown-rhib-s2's tumble).

- a spawn group's hackable crate (`Kind::Crate`: components.json's Rigidbody, frozen rotation axes as above, over
  the library colliders less the inactive `LaptopCollision`, `kinds::laptop_off`) and `ItemPickup` (`Kind::Item`
  over its prefab's own `itemModel`), dropped at rest at the spawn point (`bodies::spawned`). A CH47's crate stays
  with `events::fall`.

Bodies waiting to join do so in spawn order (`bodies::sort_by_spawn`): PhysX solves small islands in the order their
bodies entered the scene and packs four contacts into one SIMD block, so the order decides last bits. The Transform
takes the pose's rotation renormalised (`rsf_physx::State::transform_q`). A booted save's bodies join in the save's
file order, in two passes (`physx/load_join.rs`).

A pair meets when the layer matrix allows it and neither collider's `excludeLayers` names the other's layer (filter
word3): a barrel's inner capsule meets no body, a helicopter's hull no dropped item or corpse.

A vehicle spawned into others has no one right track: in `data/repro/ram-beside-bike.txt` vanilla's own six pairs with
bit-equal relative poses end up to 18 m apart after three seconds. Compare the spread over many pairs, never one track.

A body sphere-simulated in PhysX mode (`ItemBody`) is a Rigidbody in vanilla,
so its colliders are not added as statics. `RSF_PX_WORLDMODELS` points the scene at a staged bake.

Saved bodies of these types join awake, where they lie, once their cell is loaded (a replay's: as recorded).

## Recorded inputs (captures after 2026-11-10, docs/net/TAP.md `BodyTap`)

- **Body facing.** Drops fly along `eyes.bodyRotation` (`entity::body_facing`, ported: ServerInit's
  transform, then each finalized tick that turned or validly moved; RespawnAt leaves it). A window's
  save holds the transform, not the body, so a replay applies vanilla's `body` records (at each
  `rsf.mark` and at each launch or corpse); a differing value logs at target `body_facing`.
- **Corpse launch.** RandTap site `BaseCorpse.SetupRigidBody`. Ported: `OnKilled`'s
  velocity-change push `(attackNormal + up·0.5).normalized` (`velocity::corpse_push`; the suicide's
  pooled HitInfo is cleared, so it points at the world origin); a mounted player's velocity is not
  added. Both paths apply it (`VelocityChange`: PhysX `addForce(eVELOCITY_CHANGE)`, sphere: added).
- **Drop rotation.** Items with `AlignWorldModelOnDrop` (backpacks, a flag, the minigun ammo pack)
  spawn at `Euler(WorldModelDropOffset) · Euler(0, LookRotation(v).y, 0)` (`world_item::drop_rotation`);
  all others at identity.
- **Launch records.** BodyTap `launch` (each dropped item's, bag's and corpse's spawn: pose,
  velocities, `Time.time`). A client sees a drop only when it subscribes, possibly seconds late, so
  the replay takes each recorded body's spawn time and place from it (`tools/replay` `launches`),
  and a launch joins on vanilla's fixed-step grid (`physx::grid`). Ours' adds equal every record
  bit for bit.
- **RigidSim IDs.** `launch` and `save_body` carry `rid`: the body takes vanilla's ID (`physx::ids`).
- **Saved bodies.** Vanilla rounds through Euler on load (`BaseEntity.Load`), so live play keeps the
  save's angles. A live save's in-memory quaternion is not its Euler angles (repro r2: 4 of 4 differ
  by ulps), so a replay restores `save_body`'s pose, velocities and sleep state (`physx::saved`).
- **Deployables are statics.** Piano, electrical branch and CCTV carry no Rigidbody (DropOracle
  `nrb 0 0`, `crates/rsf-physx/data/drop-deployable-cases.txt`). In isolation piano-tumble is
  bit-exact, piano-top 4 ulp (1e-8 m), the branch differs by the sleep step only, and CCTV's one
  rotated child collider has a lossy scale 2 ulp off (the rotated-child gap, research/physx-spike.md
  § Blockers).

The scene follows research/physx-spike.md (§ Facts, § Sleep rule) and is created at the first
fixed step that has a body. It holds:
- the terrain heightfield and this map's world-generation meshes,
- map placements, loaded per 32 m cell around each body,
- entity colliders (`EntityColliders`) inside loaded cells, synced every step. A moved entity's
  actors get `setGlobalPose`, as Unity syncs a moved static collider (no wake).

Only layers that some body collides with are added (`cells::BODY_LAYERS`): Unity suppresses every other
pair, so those neither touch nor count toward sleep.

No step asks every entity: which rides and saved bodies could join is kept from spawn to kill (`census`), which entities'
colliders to compare comes from component ticks (`entity_actors/touched.rs`). Something new that a collider's placement
hangs on needs its tick or a place in `Touched::watched`. `RUST_LOG=physx_times=debug` prints a step's cost by part once
a minute.

World models come from `out/physics/<build>/worldmodels.bin` (`Physics::world_models`), baked
from every world model items.json names and the burlap sack (`task physics:worldmodels`); the
model is the sphere path's (`item_physics::world_model::item_model`, docs/server/METABOLISM.md
§ Dropped items). One without colliders is left where it is (`PhysxBody::Left`). The scene steps at `FIXED_DT` on
`PhysicsClock`. An awake body's pose goes into `Transform` (rotation through
`Quaternion.eulerAngles`), and its position tick sends it.

## Merges (`on_touches`)

A vehicle's `collisionDetectionMode` is its prefab's (components.json, `rb_flags::authored_ccd`), Discrete while it is
kinematic; `Continuous` is swept against statics only (rsf-physx `cpp/ccd.cpp`).

`DroppedItem.ServerInit` adds `EntityCollisionMessage`, whose `OnCollisionEnter` calls
`OnCollision` (→ `merge::on_collision` → `OnDroppedOn`). The filter shader asks for
`eNOTIFY_TOUCH_FOUND` on dynamic–dynamic pairs (a report flag; the solver is unchanged), and
the scene's one callback (`cpp/events.cpp`, also the `RSF_PX_CONTACTS` dump) collects each
actor pair whose touch began (`rsf_physx::World::touches`). After each step every pair calls
actor 0's `OnCollision`, then actor 1's, each skipped once either is destroyed. Verified against
vanilla (docs/archive/physx/physx-stage14.md): actor 0, the higher RigidSim ID, is absorbed. A killed body leaves the scene at
the next step (`bodies::remove_gone`). A replay with pins applies the recording's merges
instead; with `RSF_PX_MERGES=1` it keeps the other pins (launches, forced IDs) and takes merges
from the touches.

## Interpolation (`interp`)

FireBall bodies interpolate (`m_Interpolate=1`): each frame the transform is the last two step
positions lerped by `(Time.time - fixedTime) / 0.0625`; colliders stay at the step pose. Bradley
crew fireballs' Think / NetworkPositionTick poses are bit-exact through free fall with it; they
split at the first terrain contact (§ Replay reference, stage 10). Rotation stays the step's.

## Buoyancy wakes (`buoyancy`)

`Buoyancy.CheckSleepState` runs on bags and corpses every 5 ± 1 s. It puts a sleeping body to
sleep and disables itself; at the next check, with a player within 100 m, it calls
`Rigidbody.WakeUp`. So a resting bag stirs about every 10 s, and so does whatever touches it.
That is why vanilla's bodies keep moving to a window's end. The interval draws are unrecorded:
a replay wakes a bag or corpse where its recorded track starts moving after ≥ 0.6 s at rest.
Without a replay, wakes are not modelled.

## One step (`tests/physx_one_step.rs`)

Which term of a driven vehicle's step is wrong: every recorded step's body, inputs and wheel state go into our entity,
one real 62.5 ms step runs, and the next record says what it had to be, so errors never add up. It reports per term
(body axes, turn rates, place, aim, own model) and asserts nothing. Needs a botfarm run with a probe on the vehicle's
`VehicleFixedUpdate` (`data/repro/rides-ground.probes.toml`), its map and `r1/window.sav`.

`RSF_ONE_STEP=<run> RSF_ONE_STEP_UID=<net id> [RSF_ONE_STEP_OUT=<csv>] cargo test … --features physx --test server -- one_step_from --include-ignored --nocapture`
(`RSF_PX_CONTACTS=1`: also each step's start and both ends, and our contact points). A horse's breed isn't in the record: a
led one's throttle differs where the two breeds' 0.3 of the top speed do.

A run `<name>-v<n>` played `data/repro/<name>.txt`: that script's `clear`s and foundations are the ground. The csv has a row
per step; its note holds both sides' own state and the collider below. A vehicle type needs its reader in
`physx_one_step_record.rs` (`model`, `own_state`; now Snowmobile and RidableHorse, whose rider or
leader `physx_one_step_horse.rs` places; its clock jumps to the record's, as its buoyancy waves with `Time.time`), ModularCar's and Bike's in
`physx_one_step_wheels.rs` (`wheels-drive.probes.toml`), the boats' in `physx_one_step_boat.rs` (`boats-drive.probes.toml`),
whose `a_boats_step_is_vanillas` does assert, as `a_submarines_step_is_vanillas` in `physx_one_step_sub.rs`
(`subs-drive.probes.toml`; ours keeps its rider, so a riderless step's damping is off), `a_scooters_step_is_vanillas` in
`physx_one_step_dpv.rs` (the step a `Buoyancy.Sleep` follows differs in spin: no force) and `a_balloons_step_is_vanillas`
in `physx_one_step_balloon.rs` (its steps aloft only: on the ground single steps are up to 7 mm off, cause unknown). A
kayak's stroke isn't in the record: the step of one and the next differ by it. Clocks the probe lacks (the
terrain check's) run on ours, so a surface change may come up to 0.25 s off.

Two bodies that touch (`tests/physx_pair.rs`): `RSF_PAIR=<run> RSF_PAIR_UIDS=<standing>,<spawned> RSF_PX_CONTACTS=1 …
-- pair_from_its` puts both where vanilla's bodysteps.jsonl has them, with vanilla's RigidSim ids, and prints each
step's contact points and poses. Compare the points as a set: their order, and so the solver's result, differs between
two of vanilla's own spawns 1 cm apart. Unity's broadphase hands its new pairs over from 16 hash tables keyed by the two
shapes' volume handles (UnityPlayer.so 0x1ffc3c0), and the handles are reused ones, so the order hangs on every collider the
server ever made. It only shows where a body is wedged in several others at once: there one outcome can't be compared.

## Replay reference

In a replay, a body's recorded track (`item_tracks`) is kept as a reference and not followed
(a saved body's from when PhysX takes it). When our body falls asleep, one `physx-rest` log line
compares its pose and time with vanilla's last recorded pose. Target `physx_trace` (debug) logs
each add, each awake body's step and each entity's statics.

### Results (2026-11-10; `replay` with `--server "+rsf.physx 1"`, pins on)

Dropped items (generic_world) per window, last rest against vanilla's last pose; c2c44b0 → now:

| Window | Items | Bit-exact | < 1 mm | < 1 cm | < 10 cm | Median miss |
|---|---|---|---|---|---|---|
| itemphys-poses-s10 | 16 | 0 → 0 | 1 → 0 | 2 → 3 | 5 → 7 | 0.255 → 0.215 m |
| itemphys-poses-s40 | 16 | 0 → 0 | 1 → 1 | 4 → 4 | 10 → 9 | 0.061 → 0.063 m |
| deaths-woundroll-s15 | 13 | 0 → 0 | 2 → 2 | 4 → 4 | 6 → 5 | 0.140 → 0.140 m |
| combat-kill-s3 | 18 → 20 | 0 → 0 | 0 → 0 | 9 → 9 | 14 → 16 | 0.015 → 0.015 m |
| drops-backpack-s9 | 0 → 2 | – → 0 | – → 1 | – → 2 | – → 2 | – → 0.003 m |

Bags (new): s10 12 (median 2 mm, 9 < 1 cm), s15 8 (median 2 mm), s9 2 (1 bit-exact).
Corpses (new): s9 6 (5 < 1 cm), s10 4, s3 13 (median ~0.5 m: the launch draws).

Where paths split (s10, research/physx-spike.md § Stage 6): the window's first drops leave
with the wrong yaw (hidden `eyes.bodyRotation`), and every later item lands on a pile shaped by
them, by corpses with unrecorded launches, and by saved bags whose exact quaternions the save
does not hold.

Stage 7 (body facing ported; those windows predate the records): s10 items median 0.215 →
0.162 m (< 1 cm 3, < 10 cm 7), bags 12 (median 1.5 mm, 9 < 1 cm), corpses 4 (median 0.47 m);
s40, s15 and s9 unchanged; s3 items 26 (9 < 1 cm, median 0.021 m), corpses 20 (median 0.51 m).
Fresh repro windows on drops.txt (`out/botfarm/physx/r1`, `r2` with `--keep-bodies`), records
used / stripped: r1 items 3 (median 0.339 m both: ours' ported facing already equals vanilla's
at every use), corpses 2 (median 0.677 → 0.348 m with the launch draws); r2 (the mark record
corrected ours' facing, 157° vs −95°): items 2 (median 0.048 m), corpses 3 (0.448 → 0.447 m),
saved corpse 3e-4 m.

Stage 8 (launch records, corpse push, drop rotation), stage 7 → now:

| Window | Items (n, <1 cm, median) | Corpses (n, <1 mm, median) |
|---|---|---|
| physx/r1 | 3, 0, 0.339 → 0.339 m | 2, 0 → 1, 0.348 → 0.039 m |
| physx/r2 | 2, 0, 0.048 → 0.048 m | 3, 1 → 3, 0.447 → 0.0004 m |
| itemphys-poses-s10 | 16, 3 → 3, 0.162 → 0.135 m | 4, 0 → 0, 0.466 → 0.559 m |
| itemphys-poses-s40 | 16, 4 → 4, 0.062 → 0.062 m | 1, 0 → 0, 0.161 → 0.157 m |
| physx8/r1 (new, + backpack) | 5, 3, 0.008 m | 2, 2, 0.0000 m |
| physx8/r2 (new) | 5, 4, 0.0045 m | 3, 2, 0.0002 m |

s10 bags unchanged (12, 9 < 1 cm, median 1.5 mm). Old windows lack launch records (identity and
spawn of late-seen drops stay wrong) and s10/s40 corpses lack a recorded kill direction. On the
new windows every launch is exact.

Stage 9 (shape pose through Unity's worldToLocal matrix, `rsf_physx::local_pose::unity`; material
combine modes mapped), stage 8 → now:

| Window | Items (n, <1 cm, median) | Corpses (n, exact, <1 mm, median) |
|---|---|---|
| physx8/r1 | 5, 3 → 3, 0.008 → 0.008 m | 2, 0 → 1, 2 → 2, 0.0000 m |
| physx8/r2 | 5, 4 → 4, 0.0045 → 0.008 m | 3, 0 → 1, 2 → 2, 0.0002 → 0.0000 m |
| itemphys-poses-s10 | 16, 3 → 3, 0.135 → 0.145 m | 4, 0, 0, 0.559 → 0.558 m |
| itemphys-poses-s40 | 16, 4 → 4, 0.062 → 0.062 m | 1, 0, 0, 0.157 m |

Bags unchanged (s10: 12, 9 < 1 cm, median 1.5 mm). Items still split at their first terrain
contact, before any pile contact (docs/archive/physx/physx-stage9.md).

Stage 10: that split is scene history, not PhysX code. Ours matches Unity's compile flags, and
vanilla's own result for the same case varies per boot. It depends on the other awake bodies
solved in the same task and on RigidSim ID reuse, which decides a dynamic pair's order.
Details: docs/archive/physx/physx-stage10.md.

Stage 11: vanilla's RigidSim IDs come from ~81k actors' history (recycled LIFO), so they are
recorded (BodyTap `rid`, read natively by `tools/truth/src/PxIds.cs`) and forced
(`physx::ids`; unforced actors from 2²⁴ up). Dynamic pairs now take vanilla's body order; piles
still split at the first pile contact (a narrowphase-input gap after a sleeping body wakes).
Inventory and numbers: docs/archive/physx/physx-stage11.md.

Stage 12: a sleeping body's body2World and cache entry are not re-rounded before the wake (read
natively, `RSF_DROP_CORE=1`). The per-boot variance came from vehicles still settling after boot,
which share the drop's solver task. Run the oracle with `RSF_DROP_QUIET` (`DropQuiet.cs`). In a
quiet world pile-r1 is bit-exact through the pile contact (to step 46 in one boot). What is left:
vanilla creates the wood–stones interaction two steps before ours (wider broadphase margin), which
changes sleep timing. Details: docs/archive/physx/physx-stage12.md.

Stage 13: contact distances and bounds are bit-identical to vanilla's. Unity's broadphase is
not NVIDIA's: PhysX-Custom adds a BVH broadphase (type 4). Each dynamic shape keeps a stored fat
box (± min(0.05, extent/8)), refitted only when its box leaves it, and pairs come from those
boxes. Ours ports that rule (`cpp/core/bvh_broadphase.cpp`, patched into AABBManager by build.rs;
`RSF_PX_BVH=0` = stock). With it, and the oracle's merges modelled, pile-r1 is bit-exact over all
261 steps in 4 of 7 quiet boots (two more up to step 96, where vanilla's woods jump away, one but a
corpse's sleep step). physx11/r2 items: median 0.0042 → 0.0023 m.
Details: docs/archive/physx/physx-stage13.md.

Stage 14: vanilla's step-96 "jump" was the oracle misreading bodies after a merge (pooled
DroppedItem, neighbour slot cached by `PxIds.Find`); fixed. pile-r1 now: 2 of 4 new boots
bit-exact over all 261 steps, one off by 1 ulp at the merge step, one exact to 140 (a one-step
sleep timing). In a touching pair the body with the higher RigidSim ID (PhysX's actor 0) is
absorbed (13 of 13 merges). Vehicle port plan: research/physx-stage14-vehicles.md.
Details: docs/archive/physx/physx-stage14.md.

## Not done

- Contacts drive no `PhysicsEffects`; replays pin them.
- Water drag is not modelled.
- `AdjustCenterOfMassOnDrop` is not applied.
- Staged entity colliders use stage 0.
- Monument entities can be added twice: once as a placement part, once as an entity.
- Vehicles are not bodies. Entity colliders under a kinematic Rigidbody are statics here.
- A degenerate convex part fails to cook and is left out. Build 26139947's scrap heli has one.
- itemact-throw-s31, physx mode: state≠ 224 against the ratchet's 223. Against default mode, the
  end save pairs one entity fewer (10 missing, 1 extra): an overgrazedarea (vanilla 38513) that
  default mode pairs goes unpaired, and the item_drop contents UID group goes away. Both modes drop
  38513's pin identically ("no population, spawn group or live root"), so the pairing differs at
  the end save. Pin drops at uids 38263/38265/38295/38356/38367 also flip between "uid taken" and
  "no population". Physx mode spawns or kills something that shifts uid allocation. Not traced.
- A replay's boot starts physics on the fixed grid in physx mode only (item_physics `step_fixed`).
  Default mode still runs 50 catch-up steps (3.1 s) at boot; switching it moves item EntityPosition
  stamps in 156 entries and hurt-fire-s33's probes≠ 644→660 (fix-car-sim18 A/B). In physx mode the
  catch-up let parked cars roll without CarPhysics' brakes (combat4's 11967 slid 2.6 m).
- A live save's car with `Reserved7` (ModularCar.DetermineIfStationary) joins the scene asleep. It is
  the save's only trace of `IsSleeping`; a car awake in vanilla at the mark settles a few mm here.
- combat4-climate-s38, physx mode: the body at x = 1e30 is vanilla's too: the player is moved to
  1e30, dies, and corpse 43282 and backpack 43284 spawn there and die by `OnInvalidPosition`; ours
  kills the backpack a step or two later (net_position), never networked.
- `BiomeVisuals` `EnvironmentVolumeOverrides` read the biome map (TODO(exact)); no switch the bake
  keeps has one.

## Through the ground

A thin or fast convex can lose its terrain contact and fall, at any place, landing or at rest.
`PCMContactConvexHeightfield` gathers triangles with the hull's bounds, not widened by the contact
distance; a hull just above the cell's heights gets none, and once its centre is under a triangle the
back-face cull drops it for good. UnityPlayer.so's disassembly reads the same, so the engine stays as it is.

Vanilla's script recovers: `DroppedItem.CheckValidPosition` traces from the last good collider centre on every
positional update and a hit puts the item back, 5 cm up and at rest (`item_physics::valid_position`). Bags and
corpses are not `DroppedItem`s and have no such check.
