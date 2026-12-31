# Child entities (`children/`)

What an entity's spawn creates besides itself, and what dies with it. Vanilla does this per type
(mount points in `SpawnSubEntities`, `EntityFuelSystem` storage, `VendingMachine.UpdateMapMarker`,
`HackableLockedCrate.CreateMapMarker`, prefab-nested entities through `OnParentSpawning`, …);
ours replays it from data instead of porting each type.

## Data: `<rsf.truth>/children.json`

`tools/truth` ChildrenDump (docs/truth/TRUTH-EXTRACTOR.md): every entity prefab is spawned the
way `entity.spawn` does it (CreateEntity, Spawn, `EntityParentSettings.TryDetachChildren`,
UpdateNetworkGroup) and every entity with a higher net id afterwards is recorded, in creation
order: prefab, parent (root = 0, an earlier child = k, loose = -1) and bone, pose relative to the
parent (loose: to the root), network group, `enableSaving`, whether it was nested in the root's
prefab (`embedded`), its disk save (`GetSaveCache`, hex), and whether the root's `Kill` took it
down. 361 prefabs have children (26139947). Optional: without the file nothing spawns children.
Only spawns in the same frame are seen (an `Invoke`d spawn is not).

Skipped from a template: item held entities (Limbo, or a `HeldEntity` type — loot and NPC kits
make those through the item system).

## Spawning (`children::spawn_for`)

Called after a root's `ServerInit` + immediate update by `entity.spawn` (`conn/admin_entity.rs`),
planner placement (`building::spawn`) and runtime population spawns (`populate::place`: the
spawn tick and a replay's delayed world pins; startup fills get `spawn_for_restored`'s markers). Each child: fresh net id, world pose = root pose ∘
recorded pose, network form = `saved::network_form` of the recorded disk save (parent and
`storageBox` cleared: a fresh container), group = its recorded special group (a map marker is
global — vanilla's crate marker has group 0 while its crate sits in a cell), else the parent's,
else (loose) its own cell, `SpawnedBy` link, `lifecycle::server_init`, immediate update. A parented
child carries `weapons::world_object::Parented` (snapshot = parent + local pose, `Transform` =
world pose). An embedded child's first snapshot has the prefab-local pose and no parent, then a
queued update with the parent — vanilla's `Spawn` before `SetParent`. A root in the unopened deep
sea skips its vending map markers (the dump spawned it on land; `IsInUnopenedDeepSea` makes none
until the open's `RefreshDeepSeaMapMarkers`).

Restored roots (`children::spawn_for_restored`, after `populate::init` so pinned uids are
reserved first) get only their unsaved `MapMarker` children (vending markers, crate markers) —
the save carries the rest; other unsaved children (monument spawn groups, NPC kits) belong to
systems not ported.

References between nested children (IO wires, a lift and its floors, a card table's storages, a slot machine's stake)
are dumped with the dump's net ids: `children::sibling_links` looks them up among the root's own children. A floating
city's children then run `PostMapEntitySpawn`. Zipline targets are not in truth yet.

## Kill cascade

`kill_mode` kills, children first, every entity with `SpawnedBy(e)` (vanilla `DoServerDestroy` →
`OnParentRemoved` → `Kill`, and the types whose `DestroyShared` kills what they made); loose
children that outlived the root in truth get no link. The classes that override `OnParentRemoved`
(players, dropped items, thrown explosives, recorders, pagers, purifiers) are `kill::on_parent_removed`'s. `children::link_restored` gives saved
children (a record whose `parent` is another loaded record) the same link at startup — not held
entities, Limbo entities or world items, which have their own paths.

`entid kill` follows `AdminKill`'s overrides: a vehicle module kills its vehicle (nothing off
one), a BBQ / boat building block / elevator lift its parent, a mounted weapon its parent then
itself; apartment rooms, deep-sea islands/city and the nexus dock refuse.

## Unplanned constructions (`building::unplanned`)

`entity.spawn` of a construction prefab gets the `ServerInit` state placement would give it:
default grade, `Placed` (demolishable), and for decay entities `Decay` (world decay list,
`CheckMerge`). Gotcha found here: a spawned cupboard was never visited by the decay cycle, and
vanilla's `BuildingPrivlidge.DecayTick` kills a cupboard with no block within 1.5 m on its first
visit (five world decay entities per frame: 0–0.9 s after spawn; confirmed by truth's
`watch.json`). That was batch-3's ~215 vanilla cupboard destroys.

## Status (batch-3, 2026-10-29)

batch-3 8111 → 7560 of 14152 actions differ; gate unchanged (0 everywhere). Missing vending
marker destroys 780 → ~50, crate markers 414 → ~90 → 0 (2026-10-30: markers are global, group
0, so far viewers get them too), vehicle/card-table storage and seats ~90%
gone, cupboard destroys ~75% gone. Left: firework batches (`mortarpattern`,
`confetticannon` killed together, mode 0 — firework runtime), heli-crash `fireball`s (vehicle
death), held entities of other players (`missing destroy` without a prefab: the items area),
woodbox/turret pickups and demolishes (RPC paths).

Reading a capture: `capdiff spawns <tap> [--prefab S]` lists every entity with its parent,
first snapshot, destroy (time, mode) and health changes, interleaved with `entity.spawn`/`entid`
and client RPCs on them.
