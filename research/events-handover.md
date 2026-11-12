# Events handover (fix-events8)

State of the scheduled-events port (research/porting-plan.md system 6) after the cargo ship.
Docs: docs/server/EVENTS.md (cargo ship, CH47/Bradley scope), docs/server/HELI.md.

## Done

- Cargo ship (`events/cargo/`): spawn, patrol, harbor approach/dock/leave, loot rounds, horn,
  egress, save. World check `cargoship_matches_vanilla` (`out/events8/cargo1`, scenario
  data/scenarios/cargoship.txt): 11763/11763 over 530 dumps; per-frame recapture around the egress
  zig-zag 11608/11608. Truth `cargo.json` installed as a new file in `out/truth/26139947`.
- `Transform.Rotate(axis, deg, World)` on a root: UnityPlayer.so `RotateAroundInternal`
  disassembled (icall table `unitymath_icalls.json` → objdump); `rotate_around_root` in
  rsf-physics. Its sincos is a polynomial with absolute (not relative) error: small turns are off
  by up to ~6 ulps from libm, which is why a libm spelling drifted.
- Crate pose: the slot's world rotation stored (normalized) before SetParent's local rotation.
- A rotation already stored must not go through `StoredRotation::new` again (normalize is not
  idempotent: 1-ulp flicker in the dumps).
- Heli leftover: `entity/save.rs` split (`save_player.rs`).

## Next

1. Cargo scientists: 14 `NPCSpawner`s per layout (spawngroups.json, `$root` cargoshiptest; vanilla
   shows 15 — find the 15th), `SpawnInitial` at 1 s, `dropToGround` onto the hull and parented
   by the ship's `TriggerParent`s. Needs the ship's colliders in physics (moving). The world check
   subtracts vanilla's NPCs from `children=` until then.
2. CH47 decision layer (`CH47AIBrain`), then Bradley (EVENTS.md § Scope).
3. Heli: the strafe cover box dies one rocket early in vanilla (HELI.md Known gaps): probe the box's
   `BaseCombatEntity.Hurt` in a strafe recapture.

## Gotchas

- Per-frame dumps: a scenario range needs the step (`33-370/1`, not `33-370`: the tap rejects it).
- Captures without `RSF_DET_RANDLOG=1` cannot be world-checked (the census is loaded from the dir).
- `task events:world` baseline (all six checks): airdrop 67/67, cargo 11763/11763, heli main
  1855/2660, guns 151/166, strafe 77/314, flee 240/482 (heli numbers as heli-handover.md).
