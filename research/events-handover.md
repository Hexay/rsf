# Events handover (fix-events9)

State of the scheduled-events port (research/porting-plan.md system 6) after the CH47.
Docs: docs/server/EVENTS.md (cargo ship, CH47, Bradley scope), docs/server/HELI.md.

## Done

- Cargo ship (`events/cargo/`): world check `cargoship_matches_vanilla` 11763/11763.
- CH47 (`events/ch47/`): spawn + crew, `CH47AIBrain` states, `VehicleFixedUpdate`, crate drop,
  landing/dismount. World check `ch47_matches_vanilla` (`out/events9/ch47a`) 6081/6081 (was
  5351 at the WIP checkpoint). Pins: poses per fixed step, override-altitude snap (EVENTS.md § CH47).
  Truth `ch47.json` installed in `out/truth/26139947` (from out/events9/truth).
- `TerrainMargin` planes (rsf-physics `world/margin.rs`): the crate lands off-map like vanilla.
- PhysX heightfield raycast ported bit-exact (`terrain/heightfield/physx/ray.rs`; PHYSICS.md).

## Next

1. Bake: `RandomDestroy` / `DestroyIfInMonumentNoBuildZone` (SeedEx.Seed + SeedRandom.Value
   over World.Seed; Rust users of SeedRandom: combat/drop_container.rs) — 101 ours-only colliders
   in `scene-diff`. colliders4.bin readers reject unknown sections: a new section needs a
   colliders5.bin. Fixes the flee check's extra pole mesh.
2. Bradley: plan and method map in research/bradley-recon.md (road Bradley on m2 Road_0, poses
   pinned like the CH47, `BradleyDump.cs`).
3. Cargo scientists: 14 `NPCSpawner`s per layout, `SpawnInitial` at 1 s, dropped onto the hull and
   parented by its `TriggerParent`s; needs the ship's colliders (moving). The world check leaves
   vanilla's NPCs out of `children=` until then.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`).
- Captures without `RSF_DET_RANDLOG=1` cannot be world-checked.
- The cargo check prints unmatched `EntityFuelSystem.HasFuel` draws (f346, f406) since master's
  vehicles merge; the score is unaffected. Check before trusting a cargo census diff.
- `task events:world` (2026-11-12): airdrop 67/67, cargo 11763/11763, ch47 6081/6081, heli main
  1855/2660, guns 151/166, strafe 170/314, flee 240/482.
