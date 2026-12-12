# PhysX stage 9: centre of mass and piles (2026-11-10, build 26139947)

> Archived 2026-11-24: stage record; conclusions in docs/server/PHYSX.md § Results.

Answers: `out/physx/s9/{com,pile,pile2}-answers.txt` (gitignored). Context: research/physx-spike.md.

- **Centre of mass.** DropOracle `at@x,z` (real world, absolute position), `flat@x,y,z`, and
  `worldCenterOfMass`; `drop-spike --com` tries `local_pose::Compose`. Only `MatInv`
  (physx-spike.md § Mapping 1) matches vanilla's centerOfMass and inertia, in all 12 corpse cases
  (rotated, q0, |x| 256–680). Recorded corpse launches: 9/10 bit-exact over 40 steps (were step
  1–2); the tenth splits at its first terrain contact (10 ulp). AK far: com exact, inertia 1–3 ulp
  (its child's non-uniform lossy scale).
- **Piles.** DropPile `+` lines spawn more bodies mid-case (`xbody`/`xs`); `drop-spike` replays
  them (`pile.rs`). physx8 r1/r2's drops on their own world: every item leaves vanilla at its
  **own first terrain contact** (wood step 9, 27 ulp; stones step 35, 143 ulp; angular velocity
  only), before touching another body; later bodies inherit it. Mass frames are exact. Not moved
  by avg-point, contact cache, CCD, stabilization, enhanced determinism, friction every
  iteration, frictionOffsetThreshold 0.01/0.1 or correlation distance 0.01/0.05 (`--variant`):
  the same class as rawbox-tilt's 50 ulp (physx-spike.md § Blockers), a face-down landing's
  multi-point manifold, likely a Unity PhysX-Custom patch. Corpses (spinning, edge/vertex
  landings) are exact on the same terrain.
- **Merges.** `DroppedItem.OnDroppedOn` combines stackable items on contact and may re-drop the
  stack as a new entity; ours does not (replays pin merges). It also leaks between oracle cases:
  run piles one per boot.
- **Combine modes.** Unity's PhysicsMaterialCombine (Average, Multiply, Minimum, Maximum) is not
  PxCombineMode's order (Average, Min, Multiply, Max); `statics::material` maps it now.
- **Resolved in stage 10**: the gap is vanilla's per-boot variance (solver batching, RigidSim
  ID order), not a PhysX-Custom delta: physx-stage10.md.
