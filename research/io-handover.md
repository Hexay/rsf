# Electricity handover (fix-io11)

Branch `fix-io11` (worktree `/srv/agents/work/rf-io6`), from fix-io10 + master. Every port carries
`/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs `data/vectors`,
`io-queues`, `io-logic`, `io-devices`, `io-kinetic`, `io-climate`, `io-biofuel`, `io-powergrid`;
`RSF_IO_VECTORS=<absolute dir>` runs one — a relative path silently runs none). Earlier work: git
history of this file. Docs: docs/server/DEPLOYABLES.md § IO graph (Biofuel, Powergrid bullets),
docs/server/PERSISTENCE.md § Disk form (spoil).

## Done (fix-io11)

1. **Food spoiling** (`clocks/spoil_queue.rs`): where no capture pins the spoil jobs (live play,
   lockstep world checks, captures without ClockTap spoil records; `ClockPins::spoil_recorded`)
   ours runs `FoodSpoilingWorkQueue` itself: every food item in every holder once per frame,
   `dt` = `Time.time` since its last job (`lastUpdated`, 0 on the first), values moved without
   change detection (vanilla's `setDirty` false). World check `io-biofuel-w`: both generators'
   food `dataFloat` now equal vanilla's (was 172800 vs 172784.4). Left in that diff: a trash
   pile's food, frozen in vanilla's det-end.sav by its save cache (its `countdownTimeRemaining`
   is frozen the same way) — not a spoil difference.
2. **Uid takes**: biofuel fuel merging onto the stack still takes `ItemManager.Create`'s uid
   (`Biofuel::merged`; 9 takes in io-biofuel); a loot pager (`ItemModPager`, missing from
   `truth::associated` KINDS) now creates its `pager.entity`, which was the powergrid fuse's
   off-by-one. `replay spawndiff out/vectors/io11-pg-spawns <ours>`: "first after boot: none".
   Both worlds now pair every vanilla entity (were 23/39 missing).
3. **Leftovers**: every fresh DecayEntity's template carries `decayEntity {}` (DecayEntity.Save;
   crates, the static access point); a spawned recycler is told the stage and sets
   `RecyclerTypeSyncVar` from truth `recyclerType` (`grid_queue::server_init`). World check
   `data/scenarios/io-powergrid3.txt` (vanilla `out/vectors/io-powergrid3`): red at stage 0, red
   and green at stage 4 — flags, sync vars, decayEntity equal (the old binary had none).

## Gate (09aec3c4): FAIL, not investigated (out of budget)

`tools/fixgate.sh` → `out/gate/rf-io6-20261113-204926`: build, porttags, tests, clippy ok;
regress 156 pass, 10 fail, each `state≠` +1 (ai8-herd, combat4-climate-s38, deaths-npchits-s14,
deaths2-npchits-s9, deaths4-corpseorder-s8, inv3-lifestory-s14, metab2-posy-s24,
mount-staletick, vines-descend-s11, wtimers-compost-s34). Suspects, in order: the fresh
DecayEntity template's `decayEntity {}` (every spawned crate's end-save record changes) — check
whether vanilla's window end save carries it for those prefabs; then food spoiling in windows
without recorded spoil jobs (`dataFloat` in end saves); then the pager entity's extra uid.
Next step: `replay regress` one entry with `--show` on its new state≠ path before anything else.

## Open (next)

- Gotcha: `+rsf.persist <f>` loads `<f>` when it exists — delete it before each world-check run.
- CCTV `ServerTick` (#16–17, #19): `UpdateRotation` lerps private transforms; the only observable
  effect is `Locked` from `IsObstructedByGeometry` (OverlapSphere r 0.17 + 0.2 m trace, mask
  2162688) while `Reserved5` (viewers) is set — needs ComputerStation viewing first (not ported;
  the tap's `rsf.call` cannot build a `CameraViewerId`). Porting the tick alone is dead code.
- Water-treatment GearBox (`ItemRestrictedWheelSwitch` : ItemBasedFlowRestrictor, prefab
  `GearBox.prefab`: gears, powerOutput 6, rotateSpeed 0.01, maxPowerOutputThreshold 180, decay
  0.1/s, destroyPassthroughItemEveryXSeconds 30): not started. Needs an rsf-io kind (restrictor +
  rotation), BeginRotate/CancelRotate RPCs (IsVisible 3), RotateProgress 0.1 s repeat (rotator
  alive, awake, ≤ 2 m 2D, `Reserved1`), IOInput down the output, DecayMaxPowerOutput (10 s, 1 s),
  TickDestroyPassthroughItem (1 s, `UseItem`), auto-saved sync vars rotateProgress /
  outputtedPower. Scenario: the tap's `rsf.call gb BeginRotate pl` builds the RPCMessage; check
  `rsf.give` reaches its inventory (IItemContainerEntity).
- Item uid order inside vanilla's frame-288 boat burst (rhib drybox items) and a 3-take event
  one frame late in ours (vanilla f319, ours f320: fuel_storage items) — not IO.
- `pager.entity` `ioEntity.genericInt1` (its RF frequency) unset in ours.
- Not live-checked: catchers and rentable shops on the grid (m2 has none; needs the bigmap).

## Install at merge

- New vanilla captures (world-check references): `out/vectors/io11-pg-spawns` (io-powergrid
  with `det-spawns.jsonl`), `out/vectors/io-powergrid3`. No truth changes.
