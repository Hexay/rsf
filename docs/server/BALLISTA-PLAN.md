# BallistaGun family — port plan (build 26139947)

**Done (T0–T10), superseded by docs/server/VEHICLES-SIEGE.md § Siege guns** — module map, parity status
and every open item (known divergences) live there. History: `git log -- crates/rsf-server/src/vehicle/ballista`.

Open, not a divergence: `task botfarm -- --scenarios siege` run + triage (repro pairing done).

## Aim exactness (moved from coordinator memory 2026-11-24)

Open gap (2026-11-21): MoveMountAnchor's SphereCast hit.point (rsf-physics GJK, not PhysX), 1–4 ulps from the first
call, ×50 into aimDir. ServerTick dt is pinned (tick_pins.rs, keyed by UpdateManualAim count). The rest of the aim
chain is exact; these gotchas cost the hunts that got it there:

- Truth dumps before 2026-11-03 lose -0 (Out.SignedZero).
- Vanilla probes every overload (IsSeatClipping twice); fold before counting per fn. "Called by vanilla only" on gun
  fns was mostly probe id-remap gaps: compare counts per ent first. ClampYaw parentYaw 0 vs N = call-order pairing.
- Rider eyes = the gun's eye nodes (`checks::rider_eyes`). Placed rotation = the placement quaternion
  (`PlacedRotation`), not Euler(angles).
- Transform.rotation = q stores q unwound per ancestor, root first (`local_for_world`). Mortar anchor ties between
  layer-13/0 capsules depend on whether the gun turned (`part_wins_tie`).
