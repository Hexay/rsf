# Electricity handover (fix-io28)

Branch `fix-io28` (worktree `/srv/agents/work/rf-io6`) = fix-io27 70ce532c + io28. IO ports:
`cargo test -p rsf-io --test vectors --test prefab`; IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Docs: docs/server/DEPLOYABLES.md § IO graph
(Industrial, Invoke jitter), REPLAY.md § Draw log (DoTick sites). Earlier work: git history.

## Done

- io25–io27: see git history.
- io28:
  - DoTick jitter pinned in replays: `tools/tap/src/JitterTap.cs` records
    `DoTick/<Type.Method>` per IOEntity (net id tag; AutoTurret excluded); ours `rand::jitter`
    (IO graph + `entity::invoke_handler`). Pinned only when the entity's net id equals vanilla's.
  - IndustrialCrafter (rsf-io `crafter`, server `io/industrial/`), `inventory.givebp`.
  - IndustrialStorageAdaptor: passthrough, RequestSort/SortQueue/ApplySorting (no Name mode),
    settings RPC + save/load; `item::sort` = .NET introsort.
  - Placement parents setSocketParent deployables to SupportsChildDeployables targets
    (workbench, boxes, ovens, …; `farming::parent::supports_child_deployables`).
  - Item.CanStack's blueprint-target check; loot deposit without a slot takes the first free slot
    the container accepts (crafter's blueprint slots 0–3).

## Repro (vanilla `BOTFARM_REPRO_RUN=repro-io25`, install 26139947-io, port 29315)

`up --server-dir /srv/agents/work/rust-builds/26139947-io --port 29315 --probes data/probes-io.toml`.
Scripts teleport themselves; run with `--reset`. The tap must be rebuilt + vanilla restarted
after a JitterTap change.

| script | actions | state | note |
|---|---|---|---|
| io-jitter (new) | 0/26 | battery, light, strobe equal | every DoTick draw "pin" |
| io-crafter (new) | 1/41 (doplace, pre-existing) | crafter slots/bps equal; vanilla 8 crafts, ours 6 | CheckCraft jitter unpinned: ours' crafter net id is 3 below vanilla's |
| io-adaptor-sort (new) | 1/50 (doplace, pre-existing) | box sorted order equal, adaptor equal | |

Leftover diffs are background (balloon, animals, car modules, player temps).

## Open (next)

- Net id gap in io-crafter (crafter vanilla 33169, ours 33166; ids after it re-align): not a
  give-time held entity gap (item_create / held_parent already create them as vanilla). Vanilla
  took 33166–33168 for world activity in the window (33166 a body, 33168 `keycard.entity`, a
  monument keycard spawn ours doesn't make then), so a DoPlace entity right after gets a lower id
  in ours and its id-tagged DoTick pins miss. Fix candidates: pin DoPlace ids like `spawn_ids`, or
  map draw tags through the idmap. Separately, ours' end save lacks held entities of items in
  leftover containers (rock/torch/hatchet/wiretool/bandage `.entity`, ids from before the window).
- `doplace` of a last 1-stack item: ours destroys `building_planner.entity` twice (baseline too).
- Verify `ClientUpdateCraftTimeRemaining` args (TimeUntilWithDuration serialization unknown; the
  RPC never showed in the tap — check its send condition).
- IndustrialConveyor RunConveyor (transfers, filters); storage adaptor Name sort.
- ElevatorStatic: on bigmap only inside deep-sea floating cities (children.json); class unported.
- StrobeLight: vanilla runs SelfDamage twice at enable (consecutive frames), ours once.
- TeslaCoil OnRepair live, NeonSign SetFrame, Fog/Snow PostServerLoad, Campfire WaterPurifier,
  AudioVisualisationEntity `Client_PlayAudioFrom`, Gearbox clan score.

## Installs

- `out/staged/io27/building/26139947/extra.json` → `out/building/26139947/extra.json` (snow
  machine TriggerTemperature; needed for io-snow-temp).
