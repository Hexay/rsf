# Events: airdrop

Part of docs/server/EVENTS.md (schedules there; world check: EVENTS.md § Checks).

- `CargoPlane` (`cargo_plane.rs`): `RandomDropPosition` (up to 100 `Vector3Ex.Range` tries against
  the prefab's `SpawnFilter`; the monument `PlacementMap` is not checked) unless a supply signal
  set one; `UpdateDropPosition`: a random heading, start/end 2 world sizes out at
  `HighestPoint + 250`, `secondsToTake = distance / 50 × Range(0.95, 1.05)`. `Update` from the
  frame after spawn, in net id order: at half way it spawns `prefabDrop` (global broadcast)
  where it stands, then lerps; dies at the end. Global broadcast (no `ValidBounds` kill).
  Plane Save/Load (disk) ported.
- `SupplySignal` (`supply_signal.rs`): its fuse runs `Explode` (no blast): a cargo plane with
  `InitDropPosition(position ± 20 m)`, smoke (On), `FinishUp` (kill) after 210 s.
- `SupplyDrop` (`supply_drop.rs`): parachute (Reserved3) unless a save loads, locked 300 s,
  `CheckNightLight` every 30 s; `OnCollisionEnter` (layer mask 0x40A10111) removes the
  parachute and unlocks it. Loot is the `LootContainer`'s.
- Fall (`fall.rs`): PhysX's free fall at the 1/16 s fixed step on vanilla's `Time.time` grid,
  `v = (v + g·dt)(1 − drag·dt)` on the centre of mass, the transform `com − centerOfMass`: bit
  exact. The landing is approximate (corner rays, rests level at the mean ground height): within
  ~10 cm of vanilla, which tips and slides on contact.
- Not ported: the `NetworkPositionTick` jitter (`InvokeRandomized`) of planes and drops.
