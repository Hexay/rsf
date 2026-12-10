# Vehicle bodies (helis, bikes, horses) on PhysX

Truth: `vehiclebodies.json` (docs/truth/TRUTH-EXTRACTOR.md). Server: `vehicle::conditionals::ride_bodies` (data),
`item_physics::physx::rides` (actors, `+rsf.physx.rides 1`, off by default).

## Rigidbody after ServerInit (26139947)

Every prefab sets COM/inertia by script, so `live` (spawned instance) is the source, not the prefab:

| Prefab | Mass | Notes |
|---|---|---|
| attackhelicopter | 700 | no wheels; `PlayerHelicopter.ServerInit` re-assigns `inertiaTensor` |
| scraptransporthelicopter | 2000 | 3 WheelColliders; COM (0, 0, 0.808); inertia (19082, 14356, 7940) |
| minicopter | 250 | WheelColliders |
| pedalbike | 60 | `Bike` = `CarPhysics<Bike>`: car pipeline |
| ridablehorse | 600 | COM from `centreOfMassTransform`; inertia (0, 5000, 0) |

Helis park on WheelColliders through Unity's native tyre shader (`ApplyHandbrake`: brakeTorque 10000, friction
stiffness 3); cars and bikes use CarPhysics (stiffness 0). See wheelcollider.md for the shader lift.

## Colliders the body rests on

The attack heli has 54 colliders: 48 on Vehicle Detailed (13), 5 on Vehicle World (15: the
`AttackHeli_Convex` hull and 4 capsules), 1 on 29. Layer 13 doesn't collide with Terrain: the body
rests on its layer-15 parts. A ride's actor keeps every layer (`Cells::compound(.., u32::MAX)`); the
dropped-item row (entity_actors' kinematic actors) keeps only layer 13 and the heli falls through.

## Status (car-sim19)

- Attack heli as a dynamic actor: rests, wakes, gets pushed. In deaths2-carrepel-s31, vanilla's heli
  36624 moves ~1.5 m and yaws 28°→8.5°, then sleeps. Ours yaws to 46° and is still awake at the end,
  so contact outcomes diverge. The replay-pinned kinematic actor scores better (deaths2 86 vs 253 differ),
  hence default off.
- TODO(exact): VehicleFixedUpdate forces (rotor, gravity scaling), Reserved7 from actor sleep, children
  (turret, rockets) riding the actor, cells' statics beyond the dropped-item row (Deployed, Vehicle Large).
