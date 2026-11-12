# Patrol helicopter

`events/heli/`: `PatrolHelicopter` + `PatrolHelicopterAI` + `AIHelicopterAnimation`, spawned by the
`event_helicopter` schedule (`events::PORTED`). Flight moves the transform directly (no PhysX), so
it is portable bit for bit. Float maths follows Mono (wide within a statement, narrowed per
store; `math::unity`).

## Data

- truth `heli.json` (tools/truth `HeliDump.cs`): the AI's, both door guns' and the animation's
  serialized fields (floats as hex), the muzzle / rocket tube / rotor pose chains, the server gib
  pieces (`gibs`) and `PatrolHelicopter`'s fields (`heli`). truth `monuments.json` (+ type, tier,
  safe zone, `allowPatrolHeliCrash`, position bits): destinations and crash sites.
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
- `targets.rs`: `UpdateTargetList` (first in `Update`): players in the player grid's 32 m cells
  covering 150 m (`GetPlayersInSphere`, no distance check) with `GetThreatLevel` > 0.5 (cached
  30 s: a belt gun 2, three worn items 1, asleep 0) and `PlayerVisible` (a trace from 6 m under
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
  `TerrainPushback`) are PhysX-exact (docs/physics/PHYSICS.md § Sphere sweeps). Check one cast:
  `mesh-sweep-check --cast "<origin> <dir> <radius> <max> <mask>"` (hex bits; radius 0 = ray).
- Water junkpiles: vanilla boots the m2 save, whose `JunkPileWater`s sit in h1's casts from
  f1872; the world check restores that save. Their colliders are compound shapes of the root
  Rigidbody (`entity::colliders::ROOT_BODY`, PHYSICS.md § Semantics).
- Unity's native `Random` (`onUnitSphere`: wind) uses the platform libm: glibc on Linux captures.
- Known gaps (2026-11-12; main 1855/2660, guns 151/166, strafe 170/314, flee 240/482):
  - h2 dumps 45–47: `destination.y` 1 ulp from `GetGroundInfo`'s ray onto a static mesh at
    (146.15, ·, −116.58); the PhysX 4.1.2 oracle agrees with ours. Transient (h2 matches again
    from dump 51).
  - h1 from f2401 (per-frame dump 206): the break-orbit `GetAppropriatePosition` returns x
    0x43cfd3aa, vanilla 0x43cfd3a9: the seabed sphere sweep's hit point at (415.65, −49.92,
    −303.38), origin bits equal. Same class as h2's: Unity's PhysX build vs the 4.1.2 source
    oracle. Dump 49 on is downstream (h1 then skims the sea).
  - Guns, strafe and flee checks all start at dump 2 from one `TerrainPushback` sphere sweep onto
    the harbor_2 powerline pole's static CapsuleCollider: vanilla d ≈ 17.66145, ours 17.661465,
    the 4.1.2 oracle 17.661478 (static capsule sweeps: PHYSICS.md gaps). pushVec.y 1 ulp, then
    pos.y drifts. Guns (151/166): targets, bursts, damage and the bot's death match.
  - Strafe check (170/314, was 77 before the bit-exact terrain ray): `RefreshTargetPosition`
    now matches (x 130.0000153); the rest is the pole drift (≤ 0.1 mm) and rockets' y ulps
    downstream of it. Open: the cover box dies in rocket 3's frame in vanilla (ours one rocket
    later; one dump).
  - Flee check (240/482): states, zones, weakspots, flee, flares, napalm and fireball counts
    match; diffs are pose drift (≤ 6 cm early, mm later). Besides the pole: at f50
    `TerrainPushback` hits a pole MeshCollider at 14.105 m that vanilla's `RandomDestroy` removed
    at world load (ours bakes it: 101 ours-only colliders in `scene-diff`, mostly
    powerline_pole_a_climbable; the bake does not run RandomDestroy/DestroyIfInMonumentNoBuildZone).
- Localizing a drift: a scenario `rsf.dumpev` every frame around the first differing dump (e.g.
  `2401-2600/1`), captured and replayed alike, names the first frame and field.

## Checks

- World check (`task events:world`, `patrolheli_matches_vanilla`, `RSF_HELI_WORLD`):
  data/scenarios/patrolheli.txt (two helis; h1 patrols and retires, h2 is shot down). Heli lines
  exact; gibs by count, crates by flags + loot, fireballs counted only. Capture (~9 min; keep
  server.log, det-rand.jsonl, probe.jsonl): the line in the scenario. `data/vector-probes/patrolheli.toml`
  records the calls and the wave heights.
- Guns world check (`patrolheli_guns_matches_vanilla`, `RSF_HELI_GUNS`, default
  out/heli/guns1/server.log): data/scenarios/patrolheli-guns.txt (one heli, a bot with an AK in
  its sight; capture line in the file, probes `patrolheli-guns.toml`). Player lines carry health
  bits and lifestate; net ids in targets/gun tokens compare as labels.
- Strafe / flee world checks (`patrolheli_strafe_matches_vanilla`, `RSF_HELI_STRAFE`, default
  out/heli/strafe2; `patrolheli_flee_matches_vanilla`, `RSF_HELI_FLEE`, out/heli/flee2):
  data/scenarios/patrolheli-strafe.txt (guns off, a box hides the bot), patrolheli-flee.txt
  (`rsf.hit`: `OnAttacked` from a bot onto a hit bone). Rockets, napalm and boxes are dumped.
  Projectiles step on lockstep's `fixedTime` grid (`body_pins::next_fixed_step`).
- Census: `ListEx.GetRandom` is inlined into its caller; `onUnitSphere` = 2 draws
  (`rand::on_unit_sphere`).
