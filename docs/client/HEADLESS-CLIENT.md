# rsf-client: headless client (M1 step 1)

`crates/rsf-client`: a library plus the `rsf-client` binary. It joins a Rust server, keeps an entity
cache and drives a player with `Tick`s. Decisions: docs/design/M1.md. Wire spec:
research/08-protocol-handshake.md.

```
cargo run -p rsf-client -- join 127.0.0.1:28945 --walk 5 [--idle 2] [--auth steam|dev] [--no-world] [-v]
cargo run -p rsf-client -- join … --gather --map <.map> --start x,0,z --tree <netid> --ore <netid> \
    [--swings 4] [--hemp-wait 90]
```

`--gather` (`gather.rs`, needs auth level ≥ 1 for `teleportpos`): teleport to `--start`, pick
up the nearest hemp, swing the rock at the tree and the ore (approach by teleport, aim at the
bounds centre), log every `note.inv` and print them in the report. Script used for the W5
vanilla-vs-ours run (docs/server/GATHER.md).

`--cmd LINE` (repeatable): after waking, send each client console command, one second apart.
`--auth dev --userid N` joins vanilla only with the tap's `rsf.loopbackauth` on (docs/net/TAP.md).

## Bots: `rsf-client bot` (botfarm, docs/design/BOTFARM.md)

```
rsf-client bot --server 127.0.0.1:PORT --bots N [--groups G] --scenario auto|reach|gaps|<template> --seed S \
    [--surface data/surface/26139947/surface.json] [--coverage coverage.json] [--auth dev|loopback|steam] \
    [--duration SECS] [--out DIR] [--truth out/truth/26139947] [--map F.map] [--rally x,z] \
    [--rallies rallies.json] [--explore 0.15] [-v]
rsf-client rallies --map F.map [--colliders out/physics/26139947/colliders5.bin] --out rallies.json
```

G×N bots in one process (`tokio` `LocalSet`), one connection each; every connect (re-joins
included) waits for its slot, 2.5 s after the previous one (vanilla's RakNet refuses a quick second
connect from 127.0.0.1). Bot `i` is SteamID `76561190000000000 + i`, name `rsfbotI`, in group
`i % G`, so the groups' first bots join first. Groups never interact: each has its own rally and
blackboard (locks, sleepers, duels). `--auth dev` is for rsf-server (start it with `+rsf.auth dev` and `+moderatorid <id>` per id); `--auth
loopback` is for vanilla booted with `LOOPBACK_AUTH=1 OWNERS=<ids> tools/tap-run.sh`. Both send DevAuth's 32 zero bytes.
`--map` is the server's `.map`: without it the bots cannot follow the terrain or find dry ground.

Code: `crates/rsf-client/src/bot/`.

| Module | Role |
|---|---|
| `view.rs` | state model per bot, from the client's cache and `PlayerState`: pose, health, life, flags, inventory and belt, active item, nearby entities (prefab, class chain, world position, flags; parent-local children placed at their parent), the open loot panel |
| `surface.rs` | surface.json (or the built-in `fallback-surface.json`, same schema) and coverage.json |
| `truth.rs` | prefab id → class chain (`entities.json` `typeChain`), StringPool id → name; surface classes match chains without their namespace (`Rust.Ai.Gen2.Cow` = `Cow`) |
| `catalog.rs` | the action catalog: a surface RPC is available when an entity of its handler's class is near, held, is us, or is a global-group manager (`ClanManager`, `RelationshipManager`, `CommunityEntity`: no approach) and can pass the call's guards (`precond.rs`); of the classes no prefab has, only `PlayerInventory` and `SteamInventory` target us. User console commands minus a deny list, plus admin convars queried without a value; the templates whose board state allows them; one reach step per gap group. Coverage-weighted pick, ~5% of calls beyond a distance guard sent without the approach (`invalid_far`); never at another class (vanilla only says `unhandled`) |
| `precond.rs` | guard-driven preconditions (surface `guards`): `FromOwner` wants us, our held entity or its child (a weapon's mod), `IsActiveItem` us or our held entity, `FromMounted` a `BaseMountable` target or parent — the bot mounts it (`RPC_WantsMount` from where it stands, then from 1 m), calls, and dismounts (`RPC_WantsDismount`; a leftover seat is left at the next step) |
| `gaps.rs`, `routes.rs` | gap groups: the sendable surface RPCs by declaring class (~196 classes), each with its setup routes from truth `items.json` + the prefab chains — the item whose held entity is of the class (give, wield), else a prefab of it to spawn (an item's deployed prefab first; only file names one prefab has; never players, AI (livestock but bulls excepted), held entities, explosives, fire, monument/track machinery; allowed: unpowered turrets and SAM sites, a bear trap, tied-down crates, a static recycler, a well, a hackable crate) |
| `reach.rs` | a reach step: wield the item or admin `entity.spawn <file name> <pos> <dir>` 3 m ahead facing the bot (or reuse one within 15 m), run up to 6 RPCs the class chains of it and its children (a table's seat) declare and its guards allow (never-exercised first) through the generic `run_rpc`, then drop the item / `entid kill <id>` the spawn, so world and inventory stay small across scenarios |
| `args.rs` | typed argument generators per `read`: item uids (ours or the open loot's), container uids, nearby entity ids, positions near the target, `1234` for codes, ItemCmd verbs, 1 for an integer before a repeated read (a count); a `Proto` is an empty message (but a melee `PlayerAttack`, with a `spine2` bone on players), `BytesWithSize` 4 zero bytes (a 0 length reads as null: TakePhoto threw). An entry with an unknown read (`"?"`) is skipped, and so are the handlers `surface.rs` `THROWS` lists (they throw without state no bot sets up) |
| `agent.rs`, `steps.rs` | one bot: join/re-join, `intent` (send, wait for the answer, diff the state, log), terrain-following walk at 2.5 m/s that steers 1.2 m around world entities, `go_to` (walk up to 8 m, else admin `teleportpos` beside the target), wield (belt swap), place on terrain (terrain normal, a clear spot) |
| `rally.rs`, `ground.rs` | rally spots (`rsf-client rallies`) and their assignment to groups; terrain heights |
| `observe.rs` | the outcome: S2C RPCs to us/our held items/the target, toasts (`gametip.showtoast*` and the `*Toast` RPCs), console replies, spawned/destroyed entities, inventory and loot changes, corrections, kick |
| `scenario.rs` | life of a bot: join (respawn first if its sleeper died), kit, rally, then pick-and-run until `--duration`; respawn after death (and before leaving, so the next scenario finds a live sleeper), wake, hold still when a duel holds it, roam within 12 m of the rally, teleport back when farther. A template's scenario runs it on half the steps when it is ready, else picks as `auto` |
| `templates/` | `box_loot`, `lock_box`, `try_lock`, `craft`, `melee`, `shoot`, `duel_revive`, `sleep`, `loot_sleeper`, `deploy_pickup` |
| `log.rs` | `bot.jsonl` and the action × outcome histogram printed at the end |

**Pick.** A kind first — `auto`: RPC 35 %, template 15 %, console 15 %, reach 35 %; `reach`: 15 /
5 / 5 / 75 %; `gaps`: 35 / 0 / 3 / 62 % — then within it by coverage: a key vanilla never
accepted (coverage.json `count`, or sent by this process) weighs 8, else `1/sqrt(1+n)` (0.01 in
`gaps`); a gap group weighs 8 per open entry (0.2 when none is left),
×3 for the groups in its bot group's slice: groups are dealt into 4 slices by class name, and
group `g` of a scenario with seed `s` favours slice `(s + g) % 4`, so one window's groups and
consecutive scenarios sweep different classes. `--explore` of the picks are uniform. Every choice
comes from one SplitMix64 stream per bot, so a `--seed` repeats the same decisions for the same
states.

**Answer wait.** `intent` sends, then ticks until the server has answered: packets related to the
intent (RPCs to us, our held items or the target, console replies, snapshots of entities that were
not around, destroys within 10 m, our flags) went quiet for 150 ms, or none came in 300 ms; the
intent's old fixed wait is now only the cap. Median gap between a bot's intents: 0.98 s → 0.39 s.
The vanilla deploy delay after a wield (1.2 s) stays. The kit's 12 `inventory.giveid` go out at
once (vanilla runs a connection's commands in order) and the inventory is checked once.

**Rally.** Group 0: `--rally x,z`; every group: its spot from `--rallies` (farthest-point, so as far
apart as the map allows, ≥130 m wanted: a bot acts within 40 m, and vanilla networks players to
32 m cells within 2 of their own); without spots, the group's first bot's spawn moved to the
nearest dry, gentle, not dead-flat ground (`ground.rs`: vanilla's beach spawns stand in water, and
an idle bot drowns). When a placement says "Cannot build this close to …" placements pause 120 s
(with `--rallies`) or the group moves ~200 m (without); a box a template needs is then spawned
(`entity.spawn woodbox_deployed`) instead of placed. Bots farther than 12 m from the rally
teleport back; a walk the server corrects or that cannot go on ends in a teleport back rather
than a retry.

**`rsf-client rallies`** grids the `.map` every 10 m and keeps points over the sea with < 3 m of
relief within 8 m, no river/lake/beach/ocean topology within 12 m and no road/rail within 6 m (not
Monument, Building or Cliff: they cover most of the 1000-size island), no solid Prevent_Building
collider within 20 m and no World/Default/Prevent_Movement mesh within 6 m (collider bake). Spots
outside every monument no-build volume (the PRVB triggers, `PhysicsWorld::prevent_building`, 20 m)
come first, then the most open; 30 m apart; it logs how many points each check removed. Seed
12345 has no buildable spot: Harbor's volume covers what the road leaves (that is why batch-2's
placements were 4000 "Cannot build this close to Harbor/Substation" toasts).

**Movement stays AntiHack-clean** by construction: ticks at 32 Hz from `Mover`, 2.5 m/s, feet on
the `.map` height, no walking into cached entities; longer moves are admin teleports. Monument and rock meshes are invisible to the
client, so a corrected walk is logged (`move:walk`, `corrections`) and abandoned.

**bot.jsonl**, one line per intent:
`{"t": s, "bot": i, "kind": "rpc|invalid_far|console|template|reach|setup|move", "action":
"Type.Name|command|template|class", "args": …, "outcome": "kicked|error|corrected|toast|loot|world|inventory|reply|silent", "detail": {…}}`
(`detail` = the Outcome fields that are set; `template` lines mark a template's start, or its
`error` when it could not go on; `reach` lines a reach step's start (`{"hold": itemid}` or
`{"spawn": file name}`) or its `error`; spawns and kills are `setup` `entity.spawn` /
`global.entid`).

### Verified (2026-10-28)

- **rsf-server**, `+moderatorid` for each of the two ids, `--rally -43.5,-31`, 2 bots, `auto`, 120 s, seed 7:
  122 intents, no panic, no kick, no AntiHack line in the server log, ForcePosition only from the
  teleports and respawns. Boxes placed, opened, items moved in and out, a code lock deployed, coded and
  locked, a box picked up with the hammer, a revolver shot and reloaded, a duel to death and respawn.
- **Vanilla 26139947** (staging, the tap runner with loopback auth and owners, seed 12345, 6 runs of 2 bots ×
  120 s): both join without Steam ("loopback auth: … approved", auth level 2), the kit arrives
  (`[ServerVar] giving …`). No movement kick in any run. Works on vanilla: teleport, giveid,
  `craft.add`, MoveItem, `BaseMelee.PlayerAttack` (players killed: "was killed by rsfbot1"),
  `CLProject` + `OnProjectileAttack` + reload, `RPC_Assist`, respawn, `RPC_OpenLoot` on world
  containers, `RPC_PickupStart`, `WorldItem.Pickup`, ~40 generic `BasePlayer`/item RPCs, console
  commands. The one kick is a finding: `RPC Error in Server_RequestLootCountdowns` (random args); the
  bot re-joins.

### Open (vanilla follow-up)

- **Placement**: seed 12345 has no buildable rally spot (Harbor's no-build volume), so on vanilla
  `DoPlace` mostly toasts and the box templates run on spawned boxes. `botfarm --world bigmap` (2000/2026)
  has 233 build-OK rally spots and vanilla places there (docs/net/BOTFARM-RUN.md § Worlds). On rsf-server the same flow places,
  loots, locks and picks up.
- **Wounding**: vanilla killed outright in every duel ("victim never wounded"); `RPC_Assist` was sent
  but never on a wounded player. rsf-server does not handle `RPC_Assist`.
- **sleep / loot_sleeper** ran on rsf-server only (`RPC_LootPlayer` reply); not yet seen on vanilla.
- No colliders on the client: rocks and monument meshes are found by being corrected (logged as
  `move:walk` with `corrections`; the bot teleports back). Vanilla logs the collider only at
  `+antihack.debuglevel 4` (an admin's violation amount is 0): e.g. `NoClip … cliff_hills_mid_d_temperate`,
  `forklift_a (4)` inside Harbor. `walk_to` steers around networked entities only, so a corridor must be
  checked against the `.map` prefab records; monument props aren't separate records, so walks inside a
  monument can't be checked.
- **Late ForcePosition after `teleport`** (open, 2026-12-11): a teleport sends ForcePositionTo plus a
  ServerFinalizePlayers ForcePositionToParentOffset in one frame. Teleports after the first also got 1–2
  more at the teleport point over 2 s later, which stopped the next `walk` at tick 1 (det-q-presence rev 4,
  out/det/presence4). Unknown which antihack check sends them; find it at debuglevel 4 before trusting a
  walk that follows a teleport.

## Policy: loopback only

`target::check_target` runs inside `Connection::open`, and `resolve_target` (CLI) requires every
resolved address to be loopback. So the library refuses a non-local server, not only the CLI. There
is deliberately no override flag (M1.md, "Client vs vanilla"). It makes one connection per process.

## Layout (shaped after azalea; plain structs, no ECS yet)

| Module | Role |
|---|---|
| `auth/` | `Auth` trait (`begin` → `Credentials`, `pump`, `end`). `SteamAuth` uses the session ticket from the running Steam client as app 252490 (feature `steam`, on by default). `DevAuth` uses a 32-byte zero token for our own server. `LoopbackAuth`: a fake SteamID with the same token, for vanilla's loopback-auth mod. |
| `target.rs` | loopback policy |
| `conn.rs` | rsf-raknet `ClientHandle` on `Profile::RUST`; one game packet per RakNet message |
| `join.rs` | pure handshake state machine: `AwaitingRequest → Authenticating → [Queued] → [LoadingWorld] → Spawning → InGame` |
| `world.rs` | `EntityCache`: Entities (full replace), EntityPosition/Flags/Destroy, GroupEnter/Leave/Destroy/Change; finds our own player by `basePlayer.userid` |
| `rpc.rs` | the server RPCs we act on (StringPool ids from out/truth/25675327/stringpool.json) |
| `movement.rs` | `Mover`: builds `PlayerTick`s and delta-encodes them with `rsf_net::TickStream` |
| `client.rs` / `dispatch.rs` | `Client::{join, wake, walk, idle, disconnect}` and per-packet dispatch |
| `action.rs` | `Action` + `Client::act`: hold, attack/swing (FIRE_PRIMARY and the PlayerAttack ride the next tick), pickup, loot, move, drop, console |
| `attack.rs` | `MeleeHit` → `PlayerAttack`; local hit point/normal = target's `InverseTransformPoint/Direction` from its cached pose (no scale) |
| `msg/` | every other client-bound message as typed events and state (`Session`), and the client-sent builders: crates/rsf-client/README.md, docs/client/MESSAGES.md |
| `state.rs` | `PlayerState { inventory, loot }`: one packet reducer for the client and rsf-game's packet tap (UpdatedItemContainer, UpdateLoot, RPC_OpenLootPanel) |

Steam: `steam_api64.dll` is delay-loaded (`build.rs`), so the `dev` path needs no DLL, and a
missing DLL gives an error message instead of a loader crash. `cargo run` puts steamworks-sys's copy
on PATH. To run the exe directly, copy the DLL next to it. Linux has no delay-load: every launch
needs `libsteam_api.so` (from `target/<profile>/build/steamworks-sys-*/out/`) beside the binary,
which has RUNPATH `$ORIGIN`; `cargo run` needs nothing. If Steam is not running, not logged in,
or offline, `SteamAuth::init` reports that.

## What the client sends, and why

- **GiveUserInformation**: magic 228, the SteamID, protocol 2634, `windows`, the persona name,
  branch `""`, the 240-byte ticket, empty EOS id and token, changeset and build time, and `en`.
  **Gotcha:** an online server applies the live Facepunch manifest's `ClientVersions` minimum
  (ConnectionAuth.cs:122-130). Our first attempt with changeset 0 was rejected with "Client update
  required. Apply "Rust - Staging Branch" update". The defaults are now `i32::MAX` (the check is
  `>=`).
- **World**: we send `World(1)` when `Approval.levelTransfer` is set, then wait for status Done.
  After 20 s we send Ready anyway.
- **Ready**: `ClientReady { clientInfo: [client.headless=rsf-client], globalNetworking: true }`.
- **Tick**: 20 Hz, sent RELIABLE_ORDERED, because the delta chain cannot survive loss [inferred:
  the client's send method is not in the server build]. The first tick is encoded against a
  NaN-poisoned baseline, so position, eyePos and deltaMs are always written. This is the
  reused-sleeper baseline gotcha from report 08 §5. Every tick sets `OnGround`, aim
  (0, yaw, 0), `eyePos = pos + 1.5 y` (PlayerEyes.EyeOffset), and FORWARD while walking.
- **Wake**: a fresh or reused player spawns asleep. A just-pressed JUMP runs `EndSleeping`
  (BasePlayer.cs:15288).
- **Walk**: 2.5 m/s in a straight line. There is no terrain model, so height is held constant. When
  the server snaps us back (RPC `ForcePositionTo*`), the walker turns 90° and continues, up to 4
  headings, until it is `metres` from the start.
- **Disconnect**: `DisconnectReason("Disconnected")`, sent ReliableUnordered + Immediate, then the
  RakNet close. This mirrors Facepunch.Raknet `Client.Disconnect`.

## Verified against vanilla (2026-10-17, staging 25675327, seed 1, size 1000, encryption 0)

The server was started by the tap runner (today `CAPTURE_SECONDS=1500 STOP_FILE=<flag> tools/tap-run.sh`), with the
RustRelay fake spectator on, using the user's Steam account. The server log shows:

```
127.0.0.1:50225/76561199362959075/yaxe Rejecting connection - Client update required. ...   (changeset 0)
yaxe with steamid 76561199362959075 joined from ip 127.0.0.1:50400 with platform windows
	NetworkId 76561199362959075 is 4705 (yaxe)
yaxe[76561199362959075] has spawned
127.0.0.1:50400/76561199362959075/yaxe disconnecting: Disconnected
```

These are the lines from the run that spawned the player. The final session reconnected to the
sleeper, and the client log shows:

- Approved at +1.3 s (Steam auth included): `level="Procedural Map" seed=1 size=1000 encryption=0
  transfer=true version="main#166613"`.
- The World transfer took 4 packets (361 prefabs, 2 paths) before Done.
- After Ready: 794 GroupEnter, 693 entities, StartLoading, ConsoleReplicatedVars (249), and
  FinishLoading 1.5 s after connect.
- The client woke on the first JUMP and walked 5.0 m with one turn. Heading 0 was blocked after
  about 0.1 m; heading 90 was clear.
- The server's own snapshot of us moved from x = 75.017 to 80.017.
- The RustRelay spectator's `EntityPosition` stream for entity 4705 ends at (80.017, 1.248, -82.198).
  That is independent proof that the server accepted the movement.

The first session walked at heading 0 (inland). The server accepted about 1.1 m, then forced us back
on every tick. No antihack line is logged at the default `antihack.debuglevel`, so the exact check
is unconfirmed [inferred: rising terrain → noclip/terrain check].

### capcheck on the capture (72093 packets: 3 client sessions + spectator)

| dir | type | total | exact |
|---|---|---|---|
| in | GiveUserInformation | 3 | 3 |
| in | World (request) | 2 | 2 |
| in | Ready | 2 | 2 |
| in | Tick | 167 | 167 |
| in | DisconnectReason | 2 | 2 |
| out | RequestUserInformation / Approved / World / ConsoleReplicatedVars / DisconnectReason | 3 / 2 / 8 / 4 / 1 | all |
| out | Entities | 22797 | 22797 (31 before the fix below) |
| out | EntityPosition / GroupEnter / GroupChange / RPCMessage / EntityFlags / PackedSyncVar / Effect / EntityDestroy / GroupLeave / GroupDestroy | 46358 / 1590 / 423 / 331 / 197 / 189 / 7 / 5 / 1 / 1 | all |

**Codec bug found and fixed.** The game's `ItemOwnershipAmount.Serialize` writes in declaration
order (username 3, reason 1, amount 2), not in field-number order. `DemoShot` likewise writes field
8 last. protoschema sorted fields by number and lost this. It now records `emit`, the write
position, asserts that Serialize and SerializeDelta use the same order, and sets `emit` only when
the order is non-ascending. protogen then encodes in `emit` order. In schema 25675327 only those two
messages changed. The regression test is
`rsf-proto` `writes_follow_the_game_serializer_order_not_field_numbers`, using the captured bytes.

The join sequence on the wire (tap, final session):

```
out RequestUserInformation → in GiveUserInformation → (+1.3 s) out Approved → in World → out World ×4
→ in Ready → out GroupEnter ×230, Entities ×2, RPC ×5, ConsoleReplicatedVars, GroupEnter ×564,
Entities ×693, RPC ×4 → in Tick … (Entities updates of us interleaved) → in DisconnectReason
```

## Not verified / open

- Encryption 1 (XOR) and 2 (EAC) are rejected with a clear error. Only encryption 0 is supported.
- There is no terrain height: walking up a slope or off a ledge depends on the turn-on-correction
  fallback. A `.map` heightmap query (rsf-world) would replace it.
- Not exercised: QueueUpdate (the server was empty), death or respawn (`RequestRespawnInformation`),
  the client keep-alive RPC (ticks already refresh `lastTickTime`), and C→S RPC/ConsoleCommand
  traffic.
- Real-client choices are guesses: Tick reliability, `ClientReady.clientInfo` keys, and the
  World-before-Ready order.
