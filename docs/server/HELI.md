# Patrol helicopter

`events/heli/`: `PatrolHelicopter` + `PatrolHelicopterAI` + `AIHelicopterAnimation`, spawned by the
`event_helicopter` schedule (`events::PORTED`). Flight moves the transform directly (no PhysX), so
it is portable bit for bit. Float maths follows Mono (wide within a statement, narrowed per
store; `math::unity`).

## Data

- truth `heli.json` (tools/truth `HeliDump.cs`): the AI's, both door guns' and the animation's
  serialized fields (floats as hex), the muzzle / rocket tube / rotor pose chains, the server gib
  pieces (`gibs`) and `PatrolHelicopter`'s fields (`heli`). truth `monuments.<size>.<seed>.json` of the
  loaded world (vanilla's list order; type, tier, safe zone, `allowPatrolHeliCrash`, position bits):
  destinations and crash sites, also CH47's path.
- `heli.*` convars (`[Factory("heli")]`): `heli::Convars` (`convars.rs`).

## Ported

- Spawn (`server_init`): `SetInitialDestination` (offshore: `TerrainMeta.RandomPointOffshore`,
  west removed as the deep sea always exists in vanilla), patrol; the 1 s `UpdateWind` invoke.
- `frame.rs`: `Update` in net id order (not on the spawn frame): `MoveToDestination` (with
  `TerrainPushback`), `UpdateRotation`, spotlight, animation sway, `AIThink`, retire after
  `lifetimeMinutes` (`Retire`: off 20 world sizes, `DestroyMe` in 240 s); a network update every
  0.25 s. `FixedUpdate` (every 2nd frame): the impact check.
- `states.rs`: Idle, Move, Patrol (random map point or the next unvisited monument), Orbit
  (15 points or 20 s, then break off 75 m ahead).
- `death.rs`: `Hurt` (a hit ≥ health: health 10000, `CriticalDamage`), the crash flight to the
  nearest crash-site monument within 1200 m, the spinout (8× rotation, a ground point 20–60 m off,
  10 s), `KillOfNaturalCauses`, `OnDied`: explosion marker, 10 gibs (`wreck::create_gibs`),
  8 fireballs, 4 `LockedByEntCrate`s locked by a fireball (`wreck.rs`, 1 s `Think`).
- `targets.rs`: `UpdateTargetList` (first in `Update`): players in the PlayerGrid's 32 m cells
  (`entity/player_grid.rs`: a cell moves on a moving tick or `MovePosition`, not on RespawnAt)
  covering 150 m (`GetPlayersInSphere`, no distance check) with `GetThreatLevel` > 0.5 (cached
  30 s: a belt gun 2, three worn items 1, asleep 0), not `InSafeZone` (new targets only;
  SERVER-WORLD.md § Safe zones) and `PlayerVisible` (a trace from 6 m under
  the heli to the eyes, first hit the player; night: within 40 m of the interest zone); a
  line-of-sight check each second, dropped after 6 s unseen or dead. Each kept target makes
  `CanStrafe`/`CanUseNapalm`'s draws. With targets, patrol keeps its interest zone and orbits
  don't break after 15 points.
- `guns.rs`: `DoMachineGuns` (after `AIThink`), both `HelicopterTurret`s: a random visible
  target in the gun's 80° side arc, bursts (3 s every 7 s, 0.09 s a shot) on `Time.time`, the
  muzzle chain under the animated rotor pivot; `FireGun`: a 2° cone (`bulletAccuracy`) from 2 m
  past the muzzle, 300 m trace, `bulletDamage × bulletDamageScale` via `OnAttacked`, a flesh
  impact on players, `FireGun(left, end)` RPC.
- `strafe.rs`: `StartStrafe` (a gun target lost 6 s, or the top danger zone's player in
  `UpdateTargetList`; napalm = `!ValidRocketTarget` or the 0.75 roll), `State_Strafe_*`,
  `State_OrbitStrafe_*`, `RefreshTargetPosition`, `CanSeeForStrafe`, `FireRocket` (tube chain
  under the rotor pivot, 3.9–4.1° cone, `launcher::launch` → `ServerProjectile`; a rocket keeps
  its `LookRotation` quaternion: `StoredRotation`).
- `zones.rs`: `DangerZone`s, `UpdateDangerZones`/`UpdateNoGoZones`, `FindTargetWithZones` (patrol
  orbits the top zone). `hits.rs`: `PatrolHelicopter.Hurt` (weakspots by hit bone, their
  destruction, `OtherDamaged`/`WeakspotDamaged`), `OnAttacked` → `WasAttacked`. `flee.rs`:
  `NoGoZoneAdded` → `State_Flee_*` (flares, flee marker, restricted patrol), `TryMove`.
  `save.rs`: the `helicopter` save message.
- Target filters: no-go zones and `DeepSeaManager.DeepSeaBounds` (static: centre (−5900, 0, 0),
  size 4000).
- Not ported: safe zones in the target filters (ours has no `TriggerSafeZone` volumes: needs
  monument trigger data from a bigmap truth dump), a zone's parent entity, `CreateMapMarker`, the
  `FleeMarkerId` syncvar, `SeekerTarget`, the lock fireball's parenting (spawned at the crate),
  `deepsea.enabled 0`. Orbit strafe is ported but no capture exercises it yet.

## Physics

- The wreck (gibs, fireballs, crates) is PhysX: ours rolls vanilla's draws, then `item_physics`.
- `water.rs`: vanilla's sea has waves even at `weather.ocean_scale 0` (`OceanSimulation`, not
  ported); ours traces the calm plane unless `WaveHeights` pins vanilla's `GetHeight` returns.
- Sphere sweeps against the terrain and static meshes (`GetAppropriatePosition`,
  `TerrainPushback`) are PhysX-exact (docs/physics/ORACLE.md § Sphere sweeps). Check one cast:
  `mesh-sweep-check --cast "<origin> <dir> <radius> <max> <mask>"` (hex bits; radius 0 = ray).
- Water junkpiles: vanilla boots the m2 save, whose `JunkPileWater`s sit in h1's casts from
  f1872; the world check restores that save. Their colliders are compound shapes of the root
  Rigidbody (`entity::colliders::ROOT_BODY`, docs/physics/SEMANTICS.md).
- Unity's native `Random` (`onUnitSphere`: wind) uses the platform libm: glibc on Linux captures.
- **Dive sites**: the save holds none (`DiveSite` is not saved), so vanilla's `SpawnTick` places
  8 at f1932 (`divesites` population); their `junkpile_b` meshes (layer 16) are seabed colliders
  in `GetAppropriatePosition`'s sweeps (h1 at f6676 hits divesite_d 5136). The main heli check
  fills the real populations (`populate::init`, ~5 min; the dive sites alone don't place
  vanilla's: the fill shares draws with the other populations). Fallback `RSF_EVENT_DIVE_PINS=1`:
  `populate::collider_pins` places vanilla's (`rsf.dumptype DiveSite` poses, spawn frames from
  `det-spawns.jsonl`, capture with `RSF_DET_SPAWNS`) as colliders only.
- Known gaps (2026-11-14; main 2072/2072 with `--features physx` (out/ev21/heli-main); guns
  166/166, strafe 672/672, flee 482/482; casts walk vanilla's pruner tree, docs/physics/PHYSICS.md
  § Pruner order):
  - Main's wreck fireballs (counted, not failing; 0 dumps differ on main and out/ev23/heli-f3): a spread child (`TryToSpread`: `CreateEntity`
    at the origin, then moved) whose move neither a physics query nor a `ServerMgr.Update`
    (`Physics.SyncTransforms`) syncs before the next fixed step starts that step from the origin (Unity writes an interpolated body's PhysX pose
    back first), falls and dies by `OnInvalidPosition` (`item_physics::pose_sync`; every
    `PhysicsWorld` query counts as a sync, a trigger contact does not; the fixed grid runs on
    `Time.time`; fireballs run their `syncPosition` tick; children are generation + 1). Probed
    with tools/tap `FireBallTap` (`RSF_TAP_FIREBALL=1`; out/ev23/heli-f3). Under lockstep a
    fireball's `Think`/`TryToSpread`/`Extinguish` are `InvokeHandler` entries (vanilla's list
    order within a frame: 5823's spread before 5851/5821's Thinks at f6277); every FireBall
    prefab's Rigidbody has `m_LinearDamping` 0 (the fallen ones reach y −500 on vanilla's frame).
  - Main's gibs (PhysX only; without the feature they rest on the terrain: 588 entries): 4 of
    vanilla's 10 (pieces part00/05/07/08, ids 5807/5812/5814/5815, in all four vanilla captures)
    sink through the terrain (Discrete PCM convex vs heightfield) and die at y < −500 before
    f3808. Ours (`Kind::Gib`, docs/server/PHYSX.md) drop the same four: at death 5815 is at
    vanilla's spot to 1 cm, 5807 and 5814 within 0.7 m in x/z, 5812 ~28 m off. Free flight
    matches vanilla's interpolated dump poses (`Rigidbody.interpolation` Interpolate). The wreck's
    crates must not be PhysX statics: as statics they knocked 5812 at spawn and held 5807 up.
  - The harbor_2 pole's `TerrainPushback` capsule sweep is exact since static capsules sit on
    Unity's actor pose (docs/physics/ORACLE.md § Sphere sweeps, capsules); the guns check is exact.
  - `GetAppropriatePosition`'s terrain sweeps are exact (docs/physics/NATIVE-ORACLE.md § Native oracle, terrain sweeps vs
    vanilla: Unity's heightfield bounds keep 0); `GetThrottleForDistance` widens `0.05f`.
  - Strafe box (exact): rocket 4787 takes the box 300 → 181.8 and kills the bot; the dead bot
    (no connection) runs `Invoke(KillMessage, 0)` in LateUpdate (`Invoke::KillMessage`, after the
    frame's dump), its `DestroyShared` queues `UpdateSurroundingsOnDestroy`, and the next frame's
    `NotifyNeighbours` runs the box's `GroundWatch`: no ground, `DestroyOnGroundMissing` → `Die`.
    The event checks load the building data into `Content` for it.
- **Parenting** (`parent.rs`): a heli flying through an entity's `TriggerParent` (h1 through the
  harbor swing bridge's, f5550–f5576) is parented on the physics step it enters
  (`SetParent(host, worldPositionStays)`) and unparented on the step it leaves. While parented
  every `transform.position` / `.rotation` write round-trips through the host's pose
  (`local_for_world` + `world_rotation`, `inverse_transform_point` + `world_position`): x/z turn
  −0 and y/w move by ulps. Overlap = the prefab colliders on an interest layer vs the trigger box.
  A moved host carries the heli at the next physics step; a dying host kills it
  (`BaseEntity.OnParentRemoved`). Snapshots carry the local pose and `ParentInfo` (`parent::save`).
  `localScale` at `SetParent` = `rsf_physics::math::lossy::reparent_scale` (1+1 ulp in x/z under
  the bridge, as vanilla's); nothing reads the leaf's scale yet. No capture exercises a moving or
  dying host.
  Find such writers with `RSF_TAP_HELIROT=1` (tools/tap `HeliRotTap`: logs a rotation changed
  between frames, a setter that kept other bits than the Lerp, and every heli `SetParent`).
- Localizing a drift: a scenario `rsf.dumpev` every frame around the first differing dump (e.g.
  `2401-2600/1`), captured and replayed alike, names the first frame and field.

## Checks

- World check (`task events:world`, `patrolheli_matches_vanilla`, `RSF_HELI_WORLD`):
  data/scenarios/patrolheli.txt (two helis; h1 patrols and retires, h2 is shot down). Heli lines
  exact; gibs by count, crates by flags + loot, fireballs counted only. Default capture
  out/ev21/heli-main (`RSF_DET_SPAWNS`: the dive site pins). Built with `--features
  physx` it runs `+rsf.physx 1` (gibs as PhysX bodies; `RSF_PX_WORLDMODELS` = a staged bake). Capture (~9 min; keep
  server.log, det-rand.jsonl, probe.jsonl): the line in the scenario. `data/vector-probes/patrolheli.toml`
  records the calls and the wave heights.
- Guns world check (`patrolheli_guns_matches_vanilla`, `RSF_HELI_GUNS`, default
  out/heli/guns1/server.log): data/scenarios/patrolheli-guns.txt (one heli, a bot with an AK in
  its sight; capture line in the file, probes `patrolheli-guns.toml`). Player lines carry health
  bits and lifestate; net ids in targets/gun tokens compare as labels.
- Strafe / flee world checks (`patrolheli_strafe_matches_vanilla`, `RSF_HELI_STRAFE`, default
  out/heli/strafe3: per-frame dumps f674–f704, `Explode`/`OnHealthChanged` probes; `patrolheli_flee_matches_vanilla`, `RSF_HELI_FLEE`, out/heli/flee2;
  `RSF_WORLD_PRUNER` / `RSF_WORLD_COLLIDERS` = a staged pruner dump / bake (its `.bv4` beside
  it) for every event check):
  data/scenarios/patrolheli-strafe.txt (guns off, a box hides the bot), patrolheli-flee.txt
  (`rsf.hit`: `OnAttacked` from a bot onto a hit bone). Rockets, napalm and boxes are dumped.
  Projectiles step on lockstep's `fixedTime` grid (`body_pins::next_fixed_step`).
- Census: `ListEx.GetRandom` is inlined into its caller; `onUnitSphere` = 2 draws
  (`rand::on_unit_sphere`).
