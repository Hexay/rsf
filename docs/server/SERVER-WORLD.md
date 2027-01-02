# rsf-server — world, entities, items, player snapshot

Reference half of docs/server/SERVER.md (settings, Subsystem index, port ledger and tests live there).

## World

`world::map::load`: `rsf-map` parses the `.map`; the seed comes from the vanilla file name
`proceduralmap.<size>.<seed>.<save protocol>.map` (a disagreeing `server.seed` or a file name size
that differs from `WorldData.size` is an error). `World.Checksum` is ported
(`WorldSerialization.Hash` + `Checksum`: id LE + top three bytes of each transform float, MD5).
Heights: `HeightMapData.GetHeight01` bilinear over the shorts × `3.051944e-5`, × 1000 − 500,
each statement in double and narrowed once as Mono runs it (bit-exact to vanilla's
`GetHeight`; per-op f32 is ulps off).
The −500 is inferred: vanilla 1000/12345's height layer spans −50..+51 m, the same range as its
prefabs' y, and the median |decor y − terrain| over its 685 Decor prefabs is 0.49 m (ignored
test). `World.Checksum` for that map: vanilla's Approved (out/tap/m2-vanilla) carries
`7e32b7168bfb0b5e447f87c0ca126e7d`, ours too — verified, although every vanilla generation of the
map writes a different `.map` file hash.

`FindSpawnPoint` (M1 subset): square rings of 8 m out from `rsf.spawn` to the first terrain above
1 m, standing on the ground (vanilla's final down-raycast). No SpawnHandler/tags yet.

Test map: `out/maps/proceduralmap.1000.12345.289.map`, vanilla's own (staging-25675327 `server\mapx-1000-12345-…`).
Unit and integration tests use `testing::synthetic_map` (vanilla container, one stored LZ4Stream
chunk, a 65² sloped heightmap, two prefabs, one path).

### Safe zones

`world::safe_zones`: `TriggerSafeZone.allSafeZones` from truth `safezones.<size>.<seed>.json`
(1000/12345: the fishing village sphere), on a map without one from its prefabs (`world::scene_files`). `world::safe_zone_trigger`: membership of players and
vehicles (monument zones' `interestLayers` = Vehicle World + Player Server, from
`rsf-assets-scan --behaviour TriggerSafeZone`), each physics step's trigger contacts
(`trigger_overlap`, not a query: no transform sync, as TriggerParent and hurt triggers), applied
a step late like `parent::trigger`, stored on `Player::safe_zones` / `Vehicle::safe_zones`;
`in_safe_zone` = `BaseEntity.InSafeZone` (plus `PassesHeightChecks`). BaseNPC2's bounds form:
`safe_zones::is_bounds_inside`. Wired: patrol heli new targets, Bradley targets, the sub's
torpedo (driver), the attack heli's gunner view and `Reserved10` (re-evaluated on a safe zone
enter/leave only), `BaseHelicopter.OnDied` fireballs, a sleeper's `ScheduledDeath` (`entity/scheduled_death.rs`),
damage and hostility (`combat/safe_zone.rs`), weapons (none drawn in a zone; 8 s with one in hand: `entity/hostility.rs`),
looting other players' things (`combat/safe_zone_loot.rs`).
Not ported: `TriggerSafeZoneOverride` combat zones, hostile warning zones. The truth fields `position`,
`rotation`, `lossyScale`, `maxDepth`, `maxAltitude`, `sphereRadius`/`boxCenter`+`boxSize`
default (bounds centre, identity, 1, 20, −1, world radius) on an older dump.

## Entities and visibility

- Ids: `Network.Server.TakeUID`, first id 1025 (`net_global`, spawned with the sim); the player's
  three inventory container uids are the next three ids, as in vanilla captures (player 3468 →
  containers 3469..3471).
- `NetworkVisibilityGrid` port: layers 0–5 at 16/32/64/32/32/64 m, dungeon layers 10–14 at
  100 m, `startID` 1024, near radius 4, far radius 8 (inferred from the capture's 230 + 564
  GroupEnters), switch tolerance 20; ids `start + layer<<28 | x<<14 | y`.
  `gridSize` is **16384**, inferred from vanilla group ids (layer-1 cells around 256 for a 1000 m
  map; the C# field default 100 is overridden by the prefab). Checked: both Tunnel Dwellers in the
  capture resolve to their recorded group 1077871875 (layer 4, cell 252,259). Not ported yet: deep
  sea, cave-layer overrides, tutorial islands, room groups, override convars.
- Subscriptions: `GetVisibleFromFar(own group)` (global 0, main island 2, radius-2 discs on layers
  0–2, radius 1 on caves), diffed against the current set; GroupLeave+GroupDestroy for removed,
  GroupEnter + member snapshots for added; after loading, once per `entitybatchtime` with
  vanilla's batch limits.
- Server occlusion hides far players whose line of sight is blocked: docs/server/OCCLUSION.md.
- Group moves: a moved or turned player (every `send_network_positions` entry, as vanilla's
  `NetworkPositionTick`) and ServerFall's landing schedule `UpdateNetworkGroup` 5 s later unless
  one is pending (`BaseEntity.TryScheduleUpdateNetworkGroup`); a direct `UpdateNetworkGroup`
  (RespawnAt) clears `isCallingUpdateNetworkGroup` but leaves the invoke queued, so the next move
  pushes it to +5 s (`PendingGroupUpdate.calling`); `SwitchGroup` queues it for gaining viewers,
  `EntityDestroy` for losing ones, `GroupChange` to the new group's subscribers.
- Ticks: `TickStream` per player; a tick moves the player only when it carries a position (delta
  encoding), view angles become the network rotation (wrapped to [0,360)); the position goes
  through rsf-antihack (`entity/antihack.rs`, see GATHER.md).
- Positions: `BasePlayer.SendNetworkPositions` every frame (end of Inbound) for players a tick
  moved or turned — vanilla finalizes ticks per frame (FinalizeTickParallel → NetworkPositionTick,
  BasePlayer.cs:15737-15790, 16022-16050), not at `serverTickInterval`, so the owner gets about
  one per moving tick — to every subscriber of the group including the owner, ReliableUnordered
  + Immediate.
- `ValidBounds` (`entity/valid_bounds.rs`): before the position send, a moved player outside
  (non-finite, below terrain y -500, or past one world size beyond an edge) dies
  (`OnInvalidPosition`); a moved dropped item or body is killed. A junk tick right after an
  admin teleport sticks (AntiHack is off for 2 s) and kills the bot in vanilla. Not checked: the
  scene's `worldBounds` (not extracted), DeepSea. Where vanilla's `GetID` throws (y ≥ ~2.1e11,
  `VisibilityGrid::get_id_throws`) we port the exception's aftermath: OnDied stops at the corpse
  Spawn (id taken, items gone, nothing sent) and each RespawnAt stops after its first flags, so
  the player stays dead until it leaves (hunt-15 s38).

## World entities (`+rsf.save`, `entity/saved.rs`, `entity/trees.rs`)

`world/sav.rs` reads vanilla's `.sav` (SaveRestore.Load framing, protocol 289; rsf-proto decodes
every record) — ours too: the server writes the same format (docs/server/PERSISTENCE.md), and
`player.prefab` records load as sleepers. `saved::load` ports SaveRestore.Load: `Net.sv.Reset`, duplicate uids skipped,
unknown prefabs dropped, each created record's uid registered (`RegisterUID`: new ids follow the
highest), file order kept (it is the group member order). Each entity keeps its **saved uid and
group** (vanilla's own `UpdateNetworkGroup` result; static entities recompute the same cell), and
snapshots `network_form(disk)`: spawnable/ownerInfo/resource/decay timers/storageBox/lootContainer
/electricGenerator/puzzleReset dropped, staged resources (ores) `{startHealth, stage 0}`,
`baseOven.cookSpeed` added; `save` stamps pose, time, `harborCrane.time`, `environment.engineTime`.
Saved Limbo members and held entities are `limitNetworking` (ShouldNetworkTo: parent only).
`ServerMgr.CreateImportantEntity` makes `net_global` only if the save had none.

Deferred (uid reserved, not spawned), from the 1000/12345 save (`tools/map-sav.sh`, 989
records, 916 restored; animals (BaseNPC2) are restored since, docs/server/ANIMALS.md, and
vehicles but horses since, docs/server/VEHICLES.md, and the 4 saved NPCs (shopkeepers, mission
providers) since, docs/server/NPCS.md): ridable horses, hot air
balloon 1, HackableLockedCrate 2 (rigidbody), and the children of those (saddles). Vanilla collectibles (hemp etc.) are not in a save: SpawnHandler respawns them
(not ported). Check: `tests::vanilla_world` (ignored; out/m2, out/tap/m2-vanilla from
the deleted Windows `tools/tap-client-run.ps1`, out/tap/m2-spectator from `tools/tap-run.sh`):
of the saved uids vanilla sent, 391 equal ours field for field and 67 differ only in rotation
float ulps (Unity's Euler→quaternion→Euler round trip), 0 otherwise; known gaps: EnvSync's TOD
date does not advance, IO power flags (DoorManipulator, ItemBasedFlowRestrictor), the vending
order-refresh clock. 349 trees in the 14 tree cells vanilla streamed equal ours but for scale.

`TreeManager` (the saved `tree_manager`): InitTreeGrid over TreeEntity and `globalBillboard`
BushEntity billboards (100 m cells; positions as Unity halfs, ties away from zero; scale is 1
where vanilla applies DecorScale — its MinScale/MaxScale are not in the truth dump, TODO), `SERVER_RequestTrees` (CallsPerSecond(0): a player's first only) → StartTreesBatch
cells x-1..x+2 × y-1..y+2, then SendPendingTrees each frame in rings; vanilla's 0.01 ms budget is
modelled as one non-empty cell per player per frame [inferred].

## Items and inventory (`item/`, `entity/inventory.rs`, `held.rs`, `rpc_inventory.rs`)

`ItemDefinitions` come from `<rsf.truth>/items.json` (held-entity prefabs resolved through
entities.json, bones through stringpool.json). `item/` is plain data: `ItemContainer` (Insert/
FindPosition, CanAcceptItem with the player callbacks: belt rejects NotAllowedInBelt, wear takes
wearables and the backpack only in slot 7), `Containers` (Item.MoveToContainer: stack search,
ideal slot, first free slot, stacking up to MaxStackable with ownership migration, swap, same-
container reposition; SplitItem; CanStack; GiveItem with GetIdealPickupContainer). Unit tests:
`tests::items`.

Player side: `PlayerInventory.ServerInit` (main 24, belt 6, wear 8/volume 2; uids right after the
player's), `GiveDefaultItems` in RespawnAt before its snapshot (rock then torch: item uid, held
entity uid, ownership.born, belt slots 0/1). Held entities spawn `limitNetworking` into Limbo,
then `SetOwnerPlayer` parents them to `r_prop` in the player's cell (GroupChange; children follow
the player's group moves; killed with it). `ShouldNetworkTo`: limited entities only to the parent
player. Tick `activeItem` → `UpdateActiveItem`, 0 when `PlayerBelt.CanHoldItem` fails (wounded,
sleeping, a seat without `canWieldItems`; restraints TODO) (old `SetHeld(false)`: Disabled, limited, destroyed
on others; new `SetHeld(true)`: Reserved4, visible, queued for the group; `basePlayer.heldEntity`).
Holstered weapons (`entity/holster.rs`): `UpdatedVisibleHolsteredItems` runs at the end of
`UpdateActiveItem` and 0.1 s after a holdable item enters or leaves main/belt/wear (debounced
invoke; detected per frame by `watch_holdables`): held entities sorted by `hostileScore` with
Mono's unstable `List.Sort` (`rsf_unity::dotnet_sort`), the first undeployed one per
`holsterInfo.slot` shown on its `holsterBone` (not limited, so other players get it), the rest
hidden; `currentVisState` Invis/Hand/Holster as HeldEntity's. Killing a limited held entity first
leaves for Limbo (`DoServerDestroy`'s `SetParent(null)`): its owner gets two EntityDestroys, other
viewers one. A MoveItem split into an occupied slot parks in the source container first, so a
player-only part's held entity is created, killed and created again (Item.MoveToContainer's swap).
The same per-frame watch ports `OnItemAddedOrRemoved`'s sash (`entity/sash.rs`): a hostile item
(held entity an `AttackEntity` with `hostileScore > 0`) entering main/belt/wear sets
`PlayerFlags.DisplaySash` (one `SendNetworkUpdate` of the player); `RespawnAt` clears it.
The held entity is the first `ItemModEntity`'s (the phone's second names a planner). An item
entity that is no `HeldEntity` (weapon mods: silencer, muzzle boost) never parents to a player
(`ParentToPlayer` fails): it stays limited and Disabled in Limbo, networked to no one; not yet
ported: `ParentToParent` (a mod inside a weapon shown on its held entity).
`ItemModAssociatedEntity` (`entity/associated.rs`, defs `truth/associated.rs`: phone, cassettes,
photo, head, paintable, RF listener): `OnItemCreated` spawns its prefab at the origin
(`instanceData.subEntity`); `UpdateParent` on each parent change parents it (a `slots::Child`,
bone 0, following the player's group moves) to the owner player or the `DroppedItem`, else
unparents it at the origin (`AllowNullParenting`: a corpse taking the items is not spawned yet);
`Item.Remove` (`building::pay::remove_item`, death strip, IdleDestroy) kills it. An item moved into
a loot container's top level parents it to that container's entity (`held_parent::on_entered_loot`);
riding a dropped item it follows the item's group moves (`regroup`, OnNetworkGroupChange: no
`GroupChange`; every inheriting child — slot, template or restored, e.g. a boat's seats — follows,
recursively, in net id order). `OwnedByParentPlayer` and parenting inside nested containers are not ported.
`InventoryUpdate` runs 1 s after EndSleeping then every 0.1 s and after each item RPC:
dirty containers as RPC UpdatedItemContainer (main → owner, belt → group, wear → owner + others).

RPCs (vanilla: FromOwner only, no CallsPerSecond): `MoveItem` with every vanilla check that has a
subject in M2 (slot ≥ -1, item in our containers, item/container locks, amount clamp, holster the
moved active item, target ours/unlocked/accepting input, swap rules, split + merge-back),
`ItemCmd` (locks; "drop" splits and spawns a DroppedItem — no physics, no LOS check until W3;
others → `Item.ServerCommand`, `item_mod.rs`: eating, no metabolism effects yet), `SwapHotbar` (admin/developer: `SwapHotbarWithMainRow`, `entity::swap_hotbar`). A handler that cannot read its args
kicks "RPC Error in <name>" as vanilla. Not yet: loot panels, backpacks, clothing conflicts,
temperature/condition decay, birthday/XMas extras, client skins.

## Player snapshot (`entity/save.rs`)

`BaseNetworkable.Save` {uid, group, prefabID 4108440852}; `BaseEntity.Save` {pos, rot = view
angles, time}; `BaseCombatEntity.Save` {state Alive, health}; `BasePlayer.Save` {userid, name,
playerFlags, skinCol/Tex/Mesh −1, modelState (OnGround from the prefab, Sleeping from the flag:
`UpdateModelState`), inventory, mortarCooldown = −time, respawnId ""} plus for the owner
{metabolism, empty modifiers, main container, missions {activeMission −1} after EnterGame};
non-owners get IsAdmin/IsDeveloper cleared,
health 100 and no main container. Containers: main 24 slots/flags 1, belt 6/5, wear 8/3/volume 2,
temperature 15, allowedContents 1 — vanilla's values.

Checked against vanilla by the ignored test `tests::vanilla::owner_snapshot_fields_match_vanilla`
(the RustRelay fake player's own `Entities` in out/tap/25675327 is an owner `BasePlayer.Save`):
top-level fields equal; every basePlayer field vanilla sends is sent; container shapes equal.

| | top level | basePlayer |
|---|---|---|
| vanilla (2026-10-17 capture) | baseNetworkable, baseEntity, basePlayer, baseCombat | name, userid, inventory, metabolism, modelState, skinCol/Tex/Mesh, modifiers, mortarCooldown |
| ours | same | same + playerFlags (the capture's dead fake player has flags 0) |

Values are not compared: the reference player is dead and fake (no persistantData, no missions).
