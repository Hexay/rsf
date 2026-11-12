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
- `patrolhelicopter.*` convars: `heli::Convars`.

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
- Not ported: targets and door guns, strafe/rockets/napalm, flee and danger/no-go zones, the
  `helicopter` save msg / map marker, the lock fireball's parenting (spawned at the crate),
  `deepsea.enabled 0`.

## Physics

- The wreck (gibs, fireballs, crates) is PhysX: ours rolls vanilla's draws, then `item_physics`.
- `water.rs`: vanilla's sea has waves even at `weather.ocean_scale 0` (`OceanSimulation`, not
  ported); ours traces the calm plane unless `WaveHeights` pins vanilla's `GetHeight` returns.
- Sphere sweeps against the terrain and static meshes (`GetAppropriatePosition`,
  `TerrainPushback`) are PhysX-exact (docs/physics/PHYSICS.md § Sphere sweeps). Check one cast:
  `mesh-sweep-check --cast "<origin> <dir> <radius> <max> <mask>"` (hex bits).
- Known gap: vanilla's sea has water junkpiles (`JunkPileWater`, spawn populations) that ours
  lacks. From f1872 (cap3) h1 flies low over the sea and vanilla's to-destination cast hits one
  (~52 m out, near (397, 1–6, −310)); terrain + statics miss in PhysX too. The world check
  (cap3: 1841/2660) first diverges at dump 40 from it. Fix: a capture with water junkpiles
  removed at frame 1, or their poses dumped and spawned on ours.

## Checks

- World check (`task events:world`, `patrolheli_matches_vanilla`, `RSF_HELI_WORLD`):
  data/scenarios/patrolheli.txt (two helis; h1 patrols and retires, h2 is shot down). Heli lines
  exact; gibs by count, crates by flags + loot, fireballs counted only. Capture (~9 min; keep
  server.log, det-rand.jsonl, probe.jsonl): the line in the scenario. `data/vector-probes/patrolheli.toml`
  records the calls and the wave heights.
- Census: `ListEx.GetRandom` is inlined into its caller; `onUnitSphere` = 2 draws
  (`rand::on_unit_sphere`).
