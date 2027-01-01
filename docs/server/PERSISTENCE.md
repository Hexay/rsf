# Persistence (M5 W3) — the world as vanilla's `.sav`, sleepers

`crates/rsf-server/src/persist/`. The server writes its world in vanilla's `.sav` format
(`SaveRestore.Save`) and reads it back through the same path that restores a vanilla save
(`entity::saved`, `+rsf.save`). Players who leave stay as sleepers.

```
+rsf.persist out/persist/world.sav      # loaded at startup when it exists (over +rsf.save)
+server.saveinterval 600 +server.savebackupcount 2
```

Saves: every `server.saveinterval` s (`save_regularly`, a frame's end, checked 1 s apart; written a frame after its caches fill), `server.save`
(`persist::save_command`: any admin source, no reply), and shutdown (`Sim::shutdown`: kick
everyone — they become sleepers — then `server.save`, as `ServerMgr.Shutdown`). Without `rsf.persist`
nothing is written. Writes go to `<path>.new`, flushed, renamed over `<path>`; before that
`ShiftSaveBackups` moves `<path>.1…` (at least 2 kept, `<path>.1` is the previous save). A live autosave does this on a
thread (`background.rs`), one at a time: the next isn't begun before it ends; `server.save` and shutdown wait for it.

## Save cache (`boot_cache.rs`)

In a det run an autosave reuses each entity's bytes until an `InvalidateNetworkCache` clears them, as vanilla's does;
`server.save` and shutdown clear them all first. A live server keeps none between saves. Its autosave fills them as
vanilla's `WarmUpEntityCaches` does, about 5 ms a frame (`server.saveframebudget`, `warm.rs`), writes all records in one
frame (`WriteEntities`) and drops them. What changes between those frames comes out as in vanilla: one killed is out, one
whose cache was cleared is built again, a new one is in, one changed without `InvalidateNetworkCache` is as it was filled.
`+rsf.savecheck <out.tsv>` (debug) turns the cache on there and lists, before each save, every field where kept bytes
differ from the entity now: time, uid, type, field, kept, now (`cache_audit.rs`).
Each such field is either stale in vanilla too, or a missing invalidation here.

## Format and order (`write.rs`, `save_list.rs`)

`WriteHeader`: `SAVR`, `J` + `SaveExtraData` JSON (`{"WipeId":…,"DiscoveredLivestockSpecials":[]}`,
kept from the loaded save, else a new 32-hex id), `D` + `SaveCreatedTime` (the loaded save's,
else the start's), `289`; then `[u32 len][ProtoBuf.Entity]` per entity. The order is
`BaseEntity.saveList`'s: a `HashSet` iterated in slot order, a freed slot reused by the next add
(LIFO), all reset when empty. `Networkable`'s `on_add`/`on_remove` hooks keep it, so every
spawn site — ours and the other workstreams' — is covered. `CollectibleEntity`, `OreHotSpot` and
`TreeMarker` are never added (`enableSaving` off: none occurs in any vanilla save; the dump lacks
the field), nor a prefab in the truth dir's `unsaved.json` (the bundles' `enableSaving` off:
junkpiles, wild animals, roadsigns, natural beehives, dive sites…; `rsf-assets-scan --unsaved`,
written by `tools/bake-all.sh`), nor a template child whose children.json `saved` is false (`save_list::Unsaved`: the
map markers vending machines and mission providers make again on load). A vehicle's seat is saved as its vehicle is,
whatever its prefab says; a load makes a missing one again (`children::mount_points`). Records the server loads but does not run (`entity::saved`'s deferred types: NPCs,
animals, vehicles …) keep their slot as `Dormant` and are written back as they loaded.
Held entities follow their item (`held_saving`, `Item.SetParent`): under an owner that does not
save (a pinned SpawnGroup's loot container, `populate::pinned::unsave`; an NPC's pinned children)
they leave the list (`SaveForbidden`), and come back when the item reaches a saving player, a
container or the ground. Before (hunt-7 s39): 111 of 119 `<extra>` records were these.

## Disk form (`disk.rs`, `player_disk.rs`)

`SaveInfo.for_disk` (`SaveInfo::disk`) runs the same `entity::save::save` chain as a snapshot;
`createdThisFrame`, `baseEntity.time` and `scale` are network-only. `disk::begin` turns the
network form a restored entity carries (`Restored`) back into its disk base with the loaded
record's disk-only fields (`DiskOnly`: spawnable, ownerInfo, storageBox, lootContainer, vending
pricing, generator/puzzle, decay timers, resource, baseOven; `basePlayer` and the corpse's
`streamerName` for `finish`). `disk::finish` applies the disk branches of the M1–M4 types:

| Vanilla | Disk |
|---|---|
| BaseEntity | `ownerInfo.steamid = OwnerID` (placed entities) |
| Spawnable | `spawnable.population` of a live spawnable |
| ResourceEntity / StagedResourceEntity | `resource {health}` / `{health, stage}` |
| DecayEntity | `decayTimer`, `upkeepTimer` |
| BuildingPrivlidge | `users` (userid only), `recentGroupMembers`; no network fields |
| StorageContainer | `storageBox.contents` (cupboard, workbench, boxes, loot) |
| BaseMelee / BaseProjectile | no `baseMelee`; `primaryMagazine` always |
| LootableCorpse / PlayerCorpse / BaseCorpse | `privateData` containers, no `storageBox`, `parentID` while the parent lives, a loaded `streamerName` |
| BasePlayer | unredacted flags and health, all three containers, metabolism, modifiers, `currentLife`/`previousLife`, `itemCrafter` queue, `respawnId`, the body's `localRotation` as `rot` (not the view angles; a loaded sleeper keeps its tilt), local pose and `parent` aboard something (`parent::disk`); a loaded sleeper's record kept where `BasePlayer.Load` keeps it (`respawnId`, `reputation`, `currentTeam`, paintball/tutorial, `persistantData` while unowned, the loaded life's `modifiers`, the life story's untracked stats and `timeBorn`, `loadingTimeout`/`mortarCooldown` counting down: `LoadedTimers`) |
| NPCPlayer (restored shopkeepers, mission providers) | the loaded `basePlayer` under the live flags, held item and model state |
| BaseOven | no `baseOven` (`cookSpeed` is network-only) |
| SleepingBag | `name`, `deployerID`, `showOnCompass`, `favourite`, an empty `teamMemberName` (a pooled proto's) |
| Item | the fields the server does not simulate (`name`, `text`, `cooktime`, `removetime`, `contents` …) come back as loaded (`Item.unmodelled`) |
| LootContainer | `lootContainer.countdownTimeRemaining` while the refresh countdown runs (`loot::refresh`: resumed from the save, else started by `SpawnLoot`; `SpawnLoot` again when it runs out; admins read it through `Server_RequestLootCountdowns`) |
| NPCPlayer | `loadingTimeout`/`mortarCooldown` counting down from the load (`LoadedTimers`) |
| RelationshipManager | `relationships` from the live contacts in key order, `timeSinceSeen` on realtime (`notify::contacts_save`); the team list as loaded |

Clock fields of loaded records nothing here runs (`persist::clocks`, restored and dormant alike):
`shoreDriftTimerValue`, `sinceLastBlast`, a sidecar bike's `time`, `npcVendingMachine.nextRefresh`,
`researchTimeLeft`, livestock `timers`, a Halloween dungeon's `timeAlive` — each moved on by the
time since the load as its `Save` computes it. A ported system owning one takes it out of there.
With SaveClockTap records (`clocks::save_clock`) `researchTimeLeft`, every `loadingTimeout` (a
replayed player's by SteamID, `save_rt_user`: one the window created has another net id in ours)
and `timeSinceSeen` (RelationshipManager, captures after 2026-11-08) use the entity's own
serialization realtime in each save; a loaded `lastSeenTime` re-bases on it too. The read inside
`Save` comes µs–3 ms after the tap's prefix, and vanilla stamps each `lastSeenTime` live per
player: captures after 2026-11-10 carry those reads (`until`, `seen`, `set_seen`, `save_seen`,
docs/net/TAP-CLOCKS.md) and both fields come out bit-equal (pin `rtclocks-savereads`); older ones keep
≤ 1–25 realtime ulps (hunt-13: a never-seen contact's `lastSeenTime` is 0, so its value is the
read itself). And `timeAlive`/`secondsUsed` add vanilla's
recorded f32 `deltaTime` per frame between the saves (a save frame's own Update can run after the
save: repro r1's 95 ms).
`BuriedItems.expiryTimeDiff` moves by the realtime since the load (ms; expired ones pruned).

Clocks on vanilla's frame times and unsaved phases run on a capture's recorded ticks
(`clocks/`, tap `ClockTap`, pins `clock_ticks`): the turrets' idle sweep (`IdleTick`, its
retarget draws from the recorded state) and `SendAimDir` (sentry targeting: docs/server/TURRETS.md), `MonumentBlocker.gracePeriodTimer`,
food `dataFloat` wherever the item is (`clocks/spoil.rs`: storage/shop/mailbox/horse containers,
player inventories and corpses, world items, item contents; arctic multiplier at the holder and
its `Refrigerated` flag, also set when loot spawns, a world item's own item never cold; jobs on an
item ours has not created yet, e.g. a pinned egg a few frames late, wait for it; no fridges, no
spoiled swap; `clocks/spoil_queue.rs` runs vanilla's queue itself on the food no recorded job
pins — live play, lockstep world checks, older captures, and items ours gave other uids
(backpack contents, re-rolled loot): round-robin over all food, a pinned item holding its place
unrun, the frame's recorded job count a frame, else 7 for vanilla's 0.05 ms budget (recorded:
2–17); `dt` = the `Time.time` since its last job, 0 on its first, values moved silently. Gotcha:
every job rounds to f32 (ulp 1/64 s near 48 h), so the per-item interval sets the result (drops-backpack-s21,
no records: ours' 8–21 ms jobs deduct 12 % over the elapsed time, vanilla's 6 %; 1 job per item
per frame at 240 fps deducts nothing) and
livestock `needs` (countdowns, decay, condition, grazing/drinking fill on the recorded AI flags; not
PersonalSpace or troughs; det runs, `rsf.livestock.live` replays and a server whose herd can walk (`rsf.ai`,
`rsf.navmesh` and `rsf.rustnative` all set; else its needs stay as loaded) run the queue themselves, `clocks::needs`:
every frame, round-robin, on vanilla's 0.1 ms stopwatch, det runs without a budget), NPC vending `timeToNextSalesUpdate` (`HourCheck`'s
countdown; not the interval's end). Live play and older captures (vending: before 2026-11-04):
they stay as loaded. Since 2026-11-05 also: the relationship queue's runs (`relations`, per
SteamID with vanilla's realtime: `notify::contacts_seen`), a loot refresh countdown's length
(`loot`; older captures derive it from the `SpawnLoot` draw, tools/replay `loot_ticks.rs`) and the
livestock dung timer's restart (`dung`; the dung item itself is not dropped). A loot countdown is
kept as (start, length), so its saved rest rounds as vanilla's. A loot container no save carries
(a SpawnGroup's) refreshes only at vanilla's `loot` ticks, not on a countdown of ours
(`clocks/loot.rs`): a missed refresh shifts every later pinned loot draw. Restored entities' decay
(`clocks/decay.rs`; ticks from vanilla's probe records, tools/replay `decay_ticks.rs`):
`DecayEntity.OnDecay` on vanilla's Δt (and `decayVariance` where the probe watches it; older
captures keep ours), so the cycle skips their own ticks; `ModularCar`/`HotAirBalloon.DecayTick`
on each `IsOutside()` call they make past their gates; `StopBeingDemolishable`/`StopBeingRotatable`
of placement windows no client saw. `environment.dateTime` = `metabolism::tod` (METABOLISM.md § Environment). Not ported:
new buried items (`BuriedItems.Register`: a `System.Random` 85 % roll).

## Opting in (new entity types)

A type persists when (1) it is spawned with a `Networkable` (it enters the save list) and (2)
its `Save` part in `entity::save::save` writes its state. Branch on `info.for_disk` where
vanilla's `Save(SaveInfo)` does; `finish` only knows the table above. To load: read the record
in the type's `ServerInit` (`lifecycle::server_init`) — `persist::load::SavedRecord` (the whole
record) is on every loaded entity until `persist::load::post_load`, `Restored` keeps its network
form, `DiskOnly` its disk-only fields. A type built through `Planner.DoPlace` gets `Placed` /
`Block` / `Decay` / door / workbench / growable back from `persist::rehydrate::construction`; a
`StorageContainer` gets its inventory back from `loot::server_init`. Item and container uids in a
record are registered (`Item.Load`'s `RegisterUID`) by `persist::load::register_uids`; a type that
stores items elsewhere adds its containers to `persist::load::containers`.

## Load (`load.rs`, `rehydrate.rs`, `sleeper.rs`)

`SaveRestore.Load` (`entity::saved::load`) with, per record: `DiskOnly` + `SavedRecord`, item
uids registered; a `player.prefab` record becomes a sleeper (`sleeper::spawn`). Then
`lifecycle::server_init` runs `persist::load::load_record` first: constructions (owner, flags
without the rotate/demolish windows — `BuildingBlock.Load`/`DecayEntity.Load` fromDisk; a live save
keeps them open, their unsaved invokes taken as outlasting the window —, grade,
building id with `LoadBuildingID`, grade skin colliders), held entities of a player's items
(`Held`, magazine), dropped items (`WorldItem`; only the pose is saved, so the item restarts at
rest there and settles through `item_physics`), corpses (containers, despawn clock restarted),
sleepers (`BasePlayer.Load`: inventory, health, `metabolism::load`, life stories, crafting queue, `StartSleeping`,
not Connected; a botfarm window's live save (`rsf.pins` `live_save`) keeps an overdue task's
negative `remainingTime`, so it finishes at the next `ServerUpdate` as in the running vanilla
instead of restarting). `post_load` (`PostServerLoad`): decay clocks, cupboard recent members, a resource's
saved health (staged ones restart full), health clamped to `maxHealthOverride` or the grade's max
(none when the dump has no max: vehicle modules), wounded sleepers die; not in a `live_save` window: code lockouts
end, a research starts its time over, an experiment is dropped, a wreck's crate finds its fireball again, a buried stash
leaves its group (Limbo; its decay timer is not started again: vanilla queues it only at a toggle), a player boat's
`boatSpawnTime` is the load's. A player saved seated is mounted again and, unless `AllowSleeperMounting`, put off at the
dismount point (`persist::mounted`, once the children have colliders). A vending machine
(`ContainerIOEntity`, not a `StorageContainer`) loads its stock in `vending::server_init`.

No save loaded: `ServerMgr`'s `SpawnMapEntities(FindMapEntities())` = `entity::map_spawn::spawn_fresh`
(from `determinism::start::install_free`): every map entity of truth `mapspawn.<size>.<seed>.json` (tools/truth
`MapSpawnDump`, a fresh cached-map boot: `MAP=` on truth-run.sh), or on a map without one of `mapprefabs.json` placed by
the .map's records (`entity::map_prefabs`), spawned with its
ServerInit in tap SpawnOrder's `key` order, then the scene's IO wires (`io::map_wires`) and each
node's `PostMapEntitySpawn` → `Init`. Not ported: ElevatorStatic's lift and the static
MicrophoneStand's child; ElevatorStatic/ConnectedSpeaker wires (no rsf-io node). Ours fills the
spawn populations (`populate::init`, in `Sim::new`) before them; vanilla's `InitialSpawn` runs after.

## Sleepers (`sleeper.rs`, `sleeper_loot.rs`)

`BasePlayer.OnDisconnected`: alive → holstered, looting ended, `StartSleeping` (arms `ServerFall`:
the sleeper drops onto what is under it, `entity::server_fall`; every loaded sleeper starts it too, one with a parent stops
at the first run; not in a `live_save` window), not Connected, the subscriber closed; dead → killed. Others get the
network update, not a destroy. `ServerMgr.SpawnPlayerSleeping` on the user's next join: tick
history and AntiHack reset, `PlayerInit`, `PlayerInventory.SendSnapshot`. Killed while asleep
(the M4 hurt path) it leaves a corpse and is removed (`KillMessage`, `combat::death`); the next
join is a new player. `RPC_LootPlayer` opens "player_corpse" on main, wear, belt; MoveItem takes
items out (putting items in: not yet).

Wall clock: `Persist.epoch0` (one read at startup) makes `Epoch.Current` (cupboard
`lastCountedTime`, life stories' `timeBorn`) survive restarts.

## Verification

- `tests::persist_vanilla` (`tools/data-tests.sh <log dir> persist_vanilla`): vanilla's save of 1000/12345, loaded as the server
  boots and saved at once, against `persist::reload`: a model of what vanilla's own load and save make of that file (one more Euler
  round trip per rotation, life stories, flags, camper poses), from the file and the prefabs' truth. Its `KNOWN` lists the fields
  vanilla writes from its uptime. `the_model_of_vanillas_load_makes_vanillas_next_save` checks the model without our server: a det run's
  `world.sav` through it against vanilla's `det-end.sav`; `RAN` lists what the seconds between them change.
  TODO(exact): a sleeping NPC's `ServerFall` flag, which `npc::spawn::load_asleep` doesn't set: both save tests fail on it.
- Fixed on the way: loaded containers keep their saved slots/flags (the dump's `inventorySlots`
  is wrong for ovens and workbenches; a dispenser's NoItemInput), items keep nested contents and
  cook times.
- Live botfarm saves (2026-11-03, `replay statediff --roundtrip`, docs/net/replay/STATEDIFF.md § World-state
  diff): every pinned window loads and re-saves with 0 differences against vanilla's save as its own
  `Load(fromDisk)` leaves it (shopkeepers, NPC vending stock, vehicles, sleepers, corpses, ovens).
- `tests::persist` (fixture): a foundation, doorway, door and a cupboard (auth list, a recent
  member, 120 wood) plus decay clocks and the builder's inventory survive save → restart with the
  same ids and state; every record but the builder's (connected → sleeper) saves equal; the
  restored world re-saves byte-identical; the builder's join resumes its sleeper.
- `tests::sleeper`: sleeping in place, resume with the inventory snapshot, looting, death while
  asleep, a sleeper (and its metabolism) across save/load; a settled dropped item keeps its item
  and resting place. `persist::save_list` / `write` unit tests: slot order,
  backups, header.

## Not yet

Offline metabolism of sleepers (W4's), putting items into a sleeper, the sleeper's safe-zone
death, `ReserveBotIds`, the duplicate-player check,
`navmesh` files, the burned container uids vanilla's load takes in `StorageContainer.ServerInit`.

## Still unrecorded

The M5 corpus sessions (docs/corpus/CORPUS.md `…-m5-realclient-1/2`) cover save, restart and the
sleeper rejoin; a second player's view of a sleeper, looting and killing one are uncaptured.
