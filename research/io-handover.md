# Electricity handover (fix-io12)

Branch `fix-io12` (worktree `/srv/agents/work/rf-io6`), from fix-io11 + master. Every port carries
`/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`, `io-climate`, `io-biofuel`, `io-powergrid`,
`io-gearbox`; `RSF_IO_VECTORS=<absolute dir>` runs one — a relative path silently runs none). IO
world check: `RSF_IO_WORLD=<vanilla server.log> task io:world` (default out/io-world2). Earlier
work: git history of this file. Docs: docs/server/DEPLOYABLES.md § IO graph.

## Done (fix-io12)

1. **fix-io11's gate** (10 entries +1 `state≠`): all ten were one `pager.entity <extra>` — a
   pre-window unsaved spawn-group crate (`WorldPin.unsaved`, placed by `populate/pinned.rs`)
   re-rolls its loot, and fix-io11's pager `ItemModAssociatedEntity` spawned an entity for the
   rolled pager. Vanilla saves associated entities whatever holds the item, and none of these
   windows' saves has one, so the rolled loot is ours only. Fix: `associated::from_save` — no
   associated entity is created while such a pin is placed. The ten rerun at their ceilings.
2. **Water-treatment GearBox** (`ItemRestrictedWheelSwitch`, rsf-io `gearbox.rs`): a
   `Kind::FlowRestrictor { gear: Some(_) }`; ConsumptionAmount via `Node::consumption` (flags).
   Vectors `data/vectors/io-gearbox` (322, pass; vanilla `out/vectors/io-gearbox`). World check
   `data/scenarios/io-gearbox.txt`: 4/4 (electricity's out/io-world2 still 25/25). Tap: `rsf.give`
   reaches an ItemBasedFlowRestrictor's private inventory.

## Gate

e133df69 (item 1): `tools/fixgate.sh` → `out/gate/rf-io6-20261113-220217`, all 166 entries pass
(pushed as fix-io12). The GearBox commit on top has not been gated: run the gate before merging
it. Ran so far: porttags lint, clippy on rsf-io, all IO vectors, both world checks.

## Open (next)

- GearBox leftovers: rotateProgress / outputtedPower / PassthroughItemId sync var sends
  (`GearBox::synced`; `entity/sync_vars.rs` reads values from the auto-saved bytes, which hold only
  PassthroughItemId — net-only vars need their own bytes); a restrictor's saved PassthroughItemId is
  never refreshed by ours; DoRemoves' second `OnItemAddedOrRemoved` (a MarkDirty); the rotator's
  clan score; lockstep boot phase of `TickDestroyPassthroughItem` for monument gearboxes
  (`determinism/start.rs` TABLE has only the decay).
- CCTV `ServerTick` (#16–17, #19): not tractable alone. Observable only through `Reserved5`
  (ViewerCount > 0) → `Locked` from `IsObstructedByGeometry` (OverlapSphere r 0.17 + 0.2 m trace,
  mask 2162688) and the saved yaw/pitch from `UpdateRotation`. Needs ComputerStation first
  (BaseMountable mount, `BeginControllingBookmark` → RC lookup by identifier → `InitializeControl`
  viewer list → `UpdateViewers`; `ControlCheck` invoke, `StopControl` on dismount,
  `PlayerServerInput` relay; ~300 lines of 813). The tap's `rsf.call` cannot build a
  `CameraViewerId`: a scenario would mount a player and call `BeginControllingBookmark`.
- Gotcha: `+rsf.persist <f>` loads `<f>` when it exists — delete it before each world-check run.
- Item uid order inside vanilla's frame-288 boat burst (rhib drybox items) and a 3-take event
  one frame late in ours (vanilla f319, ours f320: fuel_storage items) — not IO.
- `pager.entity` `ioEntity.genericInt1` (its RF frequency) unset in ours.
- Not live-checked: catchers and rentable shops on the grid (m2 has none; needs the bigmap).

## Install at merge

- New vanilla captures (world-check references): `out/vectors/io-gearbox` (fix-io12),
  `out/vectors/io11-pg-spawns`, `out/vectors/io-powergrid3` (fix-io11). No truth changes.
