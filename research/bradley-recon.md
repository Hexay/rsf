# BradleyAPC recon (build 26139947)

Line numbers are in `out/decomp/26139947/src/Assembly-CSharp/BradleyAPC.cs`. Vanilla is described here, not
copied. Legend: R = RNG draw, P = physics query (mask), W = WheelCollider/Rigidbody dynamics.

## 1. Spawning on our maps
- **Launch site** (`BradleySpawner`): a scene component on the launch site's `BasePath`. After 3 s it spawns at
  `interestZones[R Range(0,n)]` (`RoadSpawned=false`) and installs the BasePath. A 5 s respawn check reschedules
  with R `Range(min−var, max+var)·60` (`bradley.*` convars, `quickrespawn`). **No test map has one**: m2's
  `monuments.json` has fishing village, harbor_2, lighthouse, oil rigs, power sub and UW lab. The bigmap scene dump
  has no `launch_site`, and neither dump has a `BasePath`, `TriggerPath` or `WorldSpline`.
- **Road Bradleys** (`RoadBradleys : TriggeredEvent`): truth `events.json` `event_roadbradley`,
  `EventScheduleWipeOffset` 7.5–18 h. It runs only ≤ 24 h before a wipe (`event_hours_before_wipe`); ours skips
  it (`events/schedule.rs:71`). It tops up to `ceil(size/1000)·2` (m2 2, bigmap 4). Per Bradley: R road, R point,
  then `SpawnRoadDrivingBradley`.
- `SpawnRoadDrivingBradley` L1396: picks the road nearest the spawn and builds a `RuntimePath`. Nodes = points +
  1 m up; on a circular road (start == end) the last point is dropped and the ends are linked. Links are prev↔next
  in a HashSet, which enumerates in insertion order: [prev, next]. Interest nodes: start/end (non-circular) +
  `clamp(ceil(Length/500),1,3)` (+1 circular) points, R each (L1465). Admin:
  `bradleyapc.spawnroadbradley <pos> <dir>` (truth convars.json), a deterministic spawn with no event draws.
- **Roads**: m2 has one (`Road_0`, `out/physics/26139947/scene.1000.12345.txt`), bigmap has `Road_0..4`. They come
  from the `.map` paths named "Road" (`WorldSetup.cs:313`). Ours already parses them (`world/map.rs:71`). It needs
  a `PathInterpolator` subset: `Circular` (<0.1 m), `Min/MaxIndex`, `Length`, `GetStart/EndPoint`.
- Plan: road Bradleys on m2 through `spawnroadbradley`/`triggerevent`; keep the WipeOffset gate; BasePath and
  spawner deferred.

## 2. Method map
**Lifecycle**: `ServerInit` L1503 caches scientist ids, sets `numberOfScientistsToSpawn=4` and runs `Initialize`
L1526. It starts plain `InvokeRepeating` (no draws): `UpdateTargetList` 0/2 s, `UpdateTargetVisibilities` 0/0.5 s,
`BuildingCheck` 1/5 s. Obstacle mask "Vehicle World". `InstallPatrolPath` L1604. `Save` L1382 (network only:
engineThrottle, throttleL/R, mainGunVec, topTurretVec); `Load` L1348; position tick 0.1. `OnHealthChanged` L2222:
Reserved2 at ≤0.75, Reserved3 at <0.4. `DoSimpleAI` sets Reserved5 = `TOD_Sky.IsNight` (`metabolism/sun.rs:75`).
`DoHealing` L2234: after 600 s unattacked it heals `max/300·fixedDt`. `BuildingCheck` L1361: P `Vis.Entities`
(OBB bounds, 256), gibbing Barricade/ConstructableEntity (pose dependent).

**Path following**: `FixedUpdate` L1905, so `Time.time` = fixedTime. Order: deploy/mount updates → `DoSimpleAI` →
`DoSplineMove` | `DoPhysicsMove` → `DoWeapons` → `DoHealing`.
- `DoSimpleAI` L1805: `SetTarget` L1889. Hunt if there are targets, else Patrol (the path is cleared while
  deploying). Then `AdvancePathMovement(false)`. `turning = clamp(3·dot(dir2D,right))`; the reverse branch
  compares dot(right) with itself (quirk: keep). Stuck: W `linearVelocity·fwd < 0.5` for 10 s gives 3 s at
  throttle −0.75. Throttle = `(0.1+InvLerp(0,20,dFinal))·turnScale + slope`.
- `UpdateMovement_Patrol` L1611 (every 20 s): R `GetRandomInterestNodeAwayFrom` (≤ 20 `Range(0,n)`, rejecting
  within 10 m). `GetEngagementPath` L668 / `GetPathToClosestTurnableNode` L643 (dot ties: first in Linked order).
  `AStarPath.FindPath` (Rust.Ai/AStarPath.cs): the open list is re-sorted with an unstable `List.Sort`, so it needs
  dotnet_sort; cost = ΣF.
- `UpdateMovement_Hunt` L1719 (every 5 s while the target is unseen): `GetNodesNear(lastSeen, 30)` XZ; P
  `target.IsVisible(node+eyeY)` per node, then A*; fallback R `Range(0,near)` L1774.
- Pure maths: `AdvancePathMovement` L620, `IdealPathPosition` L606, `ClosestPointAlongPath` L1560,
  `GetLoopedIndex` L561, `PathDirection` L583, `PathComplete`/`AtCurrentPathNode` (3D ≤ stoppingDist 2),
  `IsAtFinalDestination` (2D).
- `AvoidObstacles` L1928: P `GamePhysics.Trace` sphere r3 20 m "Vehicle World". It reacts only to another
  BradleyAPC within 75°, then force-advances the path while < 26.6 m.
- `DoPhysicsMove` L1978: per-side throttles; a speed cap of 15 shaped by the corner dot plus `PathSpeedZone` OBBs
  (Lerp by deltaTime); `brake = |v| ≥ cap`. W: `ApplyBrakes`, `SetMotorTorque` (`GetGroundHit`),
  `ScaleSidewaysFriction`, `impactDamager.damageEnabled=|v|>2`. The throttles are in Save, so they can be
  compared.
- Spline (`OnSplinePathTrigger` L458, `CheckForSplineStart` L419, `DoSplineMove` L1681): deferred.

**Targeting**
- `UpdateTargetList` L1095: P `Vis.Entities(pos, searchRange 50, 133120)`. Players only (not NPC, dead, safe
  zone unless hostile, ignore list, `ai.ignoreplayers`) that pass `VisibilityTest`. Expiry after
  `memoryDuration` 45. `Sort(SortTargets)` is unstable (dotnet_sort) by `GetPriorityScore` L53: distance 10–80,
  held hostileScore 4–20, recency 10→3 s, damage 0–100.
- `UpdateTargetVisibilities` L1192; `TargetInfo.IsVisible`: seen < 1 s ago; `AddOrUpdateTarget` L1070: seen =
  t−1, adds damage. `VisibilityTest` L1160: distance < 100; P `this.IsVisible(eyes|feet+0.1, turretPos)` or the
  bounds centre of an `AlwaysAllowBradleyTargeting` vehicle; then P `SphereCast` r 0.05 turret→eyes, mask 10551297
  (a hit blocks). Non-players: `IsVisible(CenterPoint)`.
- `DoWeaponAiming` L1204: the main gun aims at the target; the top turret at list[1] if visible, else list[0].

**Weapons**
- `LateUpdate` L1329 runs **per frame** (frame dt): main turret `RotateTowards(2π/3·dt)`, top `Lerp(dt·5)`.
  `AimWeaponAt` L1303 ×3 (LookRotation in the yaw parent's space, eulers wrapped ±180, clamps). Depends on the
  hull pose.
- `DoWeapons` L1222: needs dot ≥ 0.99. Coax ≤ 40 m and visible every 0.05 s, a 1 s pause after 15. Cannon
  `FireGunTest` at ≥ 10 m. Top gun at list[1] every 0.25 s.
- `FireGun` L1255: R AimConeUtil (`insideUnitCircle`, 3°); P `GamePhysics.TraceAll` 300 m, mask 1220225809.
  Skips self and scientists; `ApplyDamage` L1287 (R `7·Range(0.9,1.1)` per entity, Bullet, flesh effect) until a
  blocker; then `CLIENT_FireGun`.
- `FireGunTest` L1570: every 0.25 s, a 5 s pause after 4. R AimConeUtil 2° around the muzzle forward. W recoil
  `AddForceAtPosition(·750, Impulse)`. Spawns `maincannonshell` (ServerProjectile, creator = self).

**Damage and death**
- `Hurt` L2214 ignores ScientistNPC. `OnAttacked` L2200: a player initiator → `TrySpawnScientists` +
  `AddOrUpdateTarget`.
- Scientists L699–1066: health-threshold groups (3), attacker ≤ 50 m. `CanDeployScientists` P `Raycast` down 2 m
  mask 8454144 + navmesh `SamplePosition` 6 m; coroutines with smoke. Their brains are unported (NPCS.md).
- `OnDied` L2127: marker, effect, `ServerGib.CreateGibs(servergibs_bradley, 3)`. 9 fireballs (12 − crates 3):
  R onUnitSphere + Range(−4,4) + Range(3,10). 3 crates: R onUnitSphere (y=0, normalised) + Range(2,3) +
  Range(1,3) + `Vector3Ex.Range(±1.75)`; each gets a runtime Rigidbody and a parented locking fireball. Then
  KillSpawnedScientists and clan score. Base velocity is 0, unlike the heli.
- `GetDamageMultiplier` L2255 (hurt triggers): `(throttle>0?10:0) + 0.5·fwdSpeed`, ×10 against vehicles. W
  velocity.

## 3. Exact vs pinned
- **Exact**: road/RuntimePath build, A*, interest picks, path bookkeeping, steering/throttle/brake (given
  pose+velocity), targets, sort, visibility, weapon cadence, cone draws, bullet traces and damage, the shell
  (ServerProjectile is deterministic), flags, healing, BuildingCheck, death draws and spawn poses.
- **Pinned**: hull position, rotation and linearVelocity per fixed step (wheels, torque, friction, recoil,
  collisions), as `events/ch47/pins.rs` does. Probe `BradleyAPC.FixedUpdate` with watch transform +
  `myRigidBody.linearVelocity`; the n-th Bradley takes stream n; record k is the step input, k+1 feeds LateUpdate.
  Turret/muzzle poses = pinned hull + ported `AimWeaponAt` locals. Replays already pin it as a root body
  (`vehicle_tracks`, VEHICLES.md).
- **PhysX after death**: gibs, fireballs and crates via `item_physics` (as the heli wreck). **Not yet**:
  scientist deployment beyond the decision; scenarios attack from > 50 m.
- Mono floats (`math::unity`): `RotateTowards` has no server port (rsf-ai `agent/rotation.rs`,
  `animal/chase.rs` have versions); eulers `math/rot.rs:43`; LookRotation `math/unity/native.rs:34`; InverseLerp
  `math/mathf.rs`.

## 4. Reuse
- AimConeUtil: `weapons/launcher.rs:31` `aim_cone_direction`. Traces: `rsf-physics/src/game.rs` (Trace :125,
  TraceAllUnordered :87, LineOfSight :166/:219); `heli/targets.rs` `trace`/`hit_entity`. IsVisible overloads:
  `entity/guards.rs:69/93/119`. Vis.Entities: `weapons/explosive/radius.rs:30`, `building/vis.rs:42` (OBB is new).
- Heli: `heli/targets.rs` (TargetInfo, `players_in_grid`), `heli/guns.rs` (`fire_gun` trace/damage loop, bursts).
  `heli/death.rs:114` `on_died` has the same fireball/crate/lock shape: lift it into a shared `events::wreck` with a
  per-entity sphere/velocity rule. `heli/wreck.rs:35` `create_gibs` reads HeliData, so pass the prefab + pieces
  instead. `heli/wreck.rs:59` `set_locking_ent`/`think`.
- Shell: `weapons/server_projectile.rs` (:27 init velocity, :138 move, :182 impact), `weapons/explosive/`.
- Hurt triggers: `vehicle/hurt.rs:255`. Bradley's Forward/LowerCrush TriggerHurtNotChild are in components.json;
  add a BradleyAPC `GetDamageMultiplier` branch there. `impactDamager` (TriggerHurtEx) is not dumped.
- Pins: `events/ch47/pins.rs` (generalise FN/streams), `body_pins::next_fixed_step`. Sort: `math/dotnet_sort.rs`.
  RNG: `rand::{range, on_unit_sphere, vector3_range}`. Navmesh: `rsf-nav/src/lib.rs:69` (scientists only).
- Fields: `events::raw_field` over truth entities.json, which already has all 102 BradleyAPC fields (searchRange
  50, memory 45, coax 0.05/15, bullet 7, stoppingDist 2, crates 3, recoil 750, health 1000, TankProtection).

## 5. Plan
`events/bradley/` (each ≤ 300 lines): `mod.rs` (state, install, server_init, invokes, hooks), `data.rs`
(bradley.json), `road.rs` (PathInterpolator subset, RunEvent, SpawnRoadDrivingBradley, convar), `path.rs`
(RuntimePath, AStarPath), `movement.rs` (Patrol/Hunt/engagement, Advance/Ideal/Looped), `drive.rs` (DoSimpleAI,
AvoidObstacles, DoPhysicsMove decisions), `pins.rs`, `targets.rs`, `turret.rs` (LateUpdate, AimWeaponAt,
DoWeaponAiming), `guns.rs` (DoWeapons, FireGun, ApplyDamage, FireGunTest), `death.rs` (OnAttacked, Hurt, flags,
healing, OnDied, BuildingCheck), `scientists.rs` (deploy decision), `save.rs`, `dump.rs`.

Truth: `tools/truth/src/BradleyDump.cs` → `bradley.json`, modelled on HeliDump. Fields as hex; local chains
root→{TurretEyePos, turret, cannon, cannon_muzzlespawn, coax_MG(+muzzle), sidepod_pivot, side_MG(+muzzle), COM};
the 4 ScientistSpawnPoints and the ScientistSpawns groups; bounds (extents.z, OBB); Rigidbody mass;
servergibs_bradley pieces; TriggerHurtEx `painSource`; MainCannonShell projectile fields. BasePath
nodes/links/interest/speed zones only once a launch-site map is in use.

Scenario `data/scenarios/bradley.txt` + `data/vector-probes/bradley.toml` (m2 + save, ocean_scale 0): b1
`spawnroadbradley` on Road_0 patrols; a bot with an AK 15–40 m away draws targeting, coax/top bursts and cone
draws, and dies; a bot at 45 m kills b1 via `rsf.hit` (no deploy; OnDied counts and loot). Probes: FixedUpdate
pose/velocity, Patrol/Hunt, `AStarPath.FindPath` ret, FireGun/FireGunTest, `VisibilityTest` ret, SetMotorTorque
args. Test `bradley_matches_vanilla` (`RSF_BRADLEY_WORLD`) like `tests/event_world.rs`. Census: onUnitSphere = 2,
AimConeUtil = 2 draws.

First three ports: (1) **data + spawn**: BradleyDump, `road.rs`, `path.rs`, server_init + Save (check spawn
pose, interest draws, entity line); (2) **drive decisions over pinned poses**: `pins.rs`, `movement.rs`,
`drive.rs`, `turret.rs` (check path index, destination, throttle/turning/brake, Save vectors); (3) **targeting +
weapons**: `targets.rs`, `guns.rs` (check target order, bursts, draws, bot health bits). Then death/wreck
(shared with the heli), BuildingCheck, healing; scientists last.
