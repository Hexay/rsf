# rsf-server — M1 step 2: server skeleton

`crates/rsf-server`: library + binary. Decisions: docs/design/M1.md; lifecycle: research/08-protocol-handshake.md.
Vanilla citations: `out/decomp/<build>/src/` (default 26139947); never copy C# into this repo.

```
cargo run -p rsf-server -- +rsf.map out/maps/proceduralmap.1000.12345.289.map +server.port 28015 +rsf.auth dev
```

Settings are vanilla-style `+name value`: `server.ip`, `server.port` (28015), `server.queryport`
(0 = game port), `player.tickrate_sv` (16, clamped 16..=128), `server.tickrate` (10, accepted,
unused), `server.hostname`, `server.level` ("Procedural Map"), `server.levelurl`,
`server.leveltransfer` (true, vanilla's), `server.favoritesendpoint`, `server.maxplayers` (500),
`nexus.endpoint`, `server.seed` (only when the file name has none), `server.playertimeout` (60),
`rsf.map` (required), `rsf.auth steam|dev` (steam, § Connection lifecycle 3),
`server.authtimeout` (60), `server.strictauth_steam` (false), `rsf.maxconnectionsperip` (5), `rsf.spawn x,z` (0,0), `rsf.spawnpoint
x,y,z[,yaw]` (every spawn exactly there; docs/net/REPLAY.md), `rsf.capture <path>`
(tap-format JSONL of every packet, docs/net/CAPDIFF.md), `rsf.query` (true: Steam A2S_INFO,
`net/query.rs`), `rsf.save <path>` (a vanilla `.sav` of the map, § World entities), `rsf.truth
<dir>` (`out/truth/25675327`: items.json + entities.json, Facepunch data read at startup, never
tracked; missing → startup error), `craft.instant` (false; docs/server/CRAFTING.md), `rsf.persist <path>` (the world file: loaded
at startup when it exists, over `rsf.save`; written on `server.saveinterval` (600), the admin
`server.save` and shutdown, `server.savebackupcount` (2) backups — docs/server/PERSISTENCE.md),
`server.identity` / `rsf.cfgdir <dir|none>` (ServerUsers' bans.cfg/users.cfg) and any admin command
as `+moderatorid <id>` (docs/server/ADMIN.md). Stdin is the server console. Ctrl+C kicks everyone
("Server Shutting Down"). Real client: docs/server/REAL-CLIENT-JOIN.md.

## Subsystem index

Folders are under `crates/rsf-server/src/` unless a crate is named; docs under `docs/server/` unless pathed.

| Subsystem | Folder | Doc | Key data / gotchas |
|---|---|---|---|
| Auth | `conn/auth/` | SERVER.md § Connection lifecycle | `+rsf.auth steam` (default, Steamworks ticket check) or `dev` (fake SteamIDs; every script/harness launch of the binary passes it) |
| World restore, data defaults | `entity/saved.rs`, `config` | § World entities | `+rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav` restores vanilla's world (`task m2:sav`); `+rsf.truth`/`rsf.colliders`/`rsf.building` default to build 26139947's outputs (`config::DEFAULT_*`); 25675327 data (`out/m2`, `out/*/25675327`) needs explicit flags, as `task replay` passes |
| Gather loop (physics, AntiHack, melee, gather, loot, spawns) | — | GATHER.md | after a change: `task capdiff:gather` + replays (CLAUDE.md § Rules) |
| Crafting | `craft/`, `craft.*` convars | CRAFTING.md | workbench level, blueprints.json |
| Building | `building/` | BUILDING.md | planner `DoPlace` (sockets, socket mods, deploy volumes, proximity), blocks/deployables/seeds, `BuildingManager`, hammer (upgrade, rotate, demolish); truth building.json parsed once (`building::source`, sockets shared with stability) + `out/building/<build>/placement.json` (`task building:bake`, tools/placebake) |
| Item consumption | `item::take` | — | Take/GetAmount/UseItem go through `item::take` only |
| Stability | `stability/` | STABILITY.md | sockets from `building::source` |
| Persistence | `persist/` | PERSISTENCE.md | `.sav` writer, load of our saves, sleepers; `+rsf.persist <path>`; a new entity type opts in through its `Save` part + `ServerInit` |
| Metabolism, medical tools, dropped-item physics | `metabolism/`, `item_physics/` | METABOLISM.md | heat sources = `TemperatureTrigger`/`ComfortTrigger` components |
| Weather | `rsf_io::climate` | WEATHER.md | truth weather.json, rain grace |
| PhysX dropped items | `item_physics/physx/` | PHYSX.md | `+rsf.physx 1`, cargo feature `physx`, off by default |
| Base life | `base/`; door logic `crates/rsf-deploy` `doors` | BASE.md (§ Doors) | doors, code/key locks in entity slots, boxes, bags/respawn, ovens; extra data = `out/building/<build>/extra.json` from `placebake --extra` |
| Animals | `animal/` | ANIMALS.md | BaseNPC2 damage, corpse + gather, bites; no AI: replays pin movement/montages/bites (`rsf.pins` `animals`) |
| AI brains | `crates/rsf-ai` (FSMs), `crates/rsf-nav` (over vanilla's libRustNative) | AI.md | |
| Player-type NPCs | `npc/`; Gen1 brains `crates/rsf-npc` (not wired) | NPCS.md; AI.md § Gen1 NPC brains | scarecrows, scientists, shopkeepers; damage, corpse; no AI: replays puppet them (`rsf.pins` `npcs`) |
| Vehicles, siege weapons | `vehicle/`; `crates/rsf-vehicle` (engines, fuel, driver input) | VEHICLES.md (§ Engines and fuel) | update RPCs, mounting, loot RPCs, hurt triggers, siege pull/reload/door, siege guns; replays pin rigid-body poses, collisions, mount decisions, helicopter deaths; anchors/triggers = truth components.json |
| Scheduled events | `events/` | EVENTS.md | EventSchedule, airdrop plane/signal/drop; truth events.json; `task events:world` |
| Patrol heli | `events/heli/` | HELI.md | truth heli.json |
| Bradley | `events/bradley/` | BRADLEY.md | truth bradley.json, `task bradley:world` |
| Turrets | `clocks/turret.rs` (idle sweep), `clocks/sentry/` (NPC sentry targeting, fire) | TURRETS.md | replays only |
| Server occlusion | `occlusion/` | OCCLUSION.md | grid = vanilla's `.dat` from `task occlusion:grid`, read not generated |
| Child entities, kill cascade | `children/` | CHILDREN.md | truth `children.json` |
| Player parenting (`TriggerParent`) | `parent/` | PARENTING.md | local tick space, parent id on the wire, 5 s AntiHack pause on leaving; volumes = truth components.json |
| Deployable/electrical RPC families | `deployable/`, one folder per family | DEPLOYABLES.md | guards from surface.json |
| IO graph (electricity) | `io/` over `crates/rsf-io` (engine-free power flow) | DEPLOYABLES.md § IO graph | |
| Signs and small deployables | `crates/rsf-deploy`, a module each | DEPLOYABLES.md § Signs | |
| Farming | `farming/` over `crates/rsf-farm` (vector-checked) | FARMING.md | plants.json + tod.json from truth; replays pin restored plants' RunUpdate phase (`plant_ticks`); `+rsf.scenario` world compare |
| ServerUsers | `users/` | ADMIN.md | bans/owners/mods in `server/<identity>/cfg`; `+rsf.cfgdir none` for tools; `+moderatorid <id>` |
| Moderation, console, RCON | `admin/`, `console::run` (command-source entry point), `rcon/` | ADMIN.md | stdin console; WebRCON `+rcon.password` |
| Clans | `clans/` | CLANS.md | ClanManager RPCs; SQLite `clans.289.db` as vanilla's; replays seed from `window.clans.db` |
| Plugins (Oxide/uMod) | `crates/rsf-plugins` + `dotnet/` | PLUGINS.md | `+rsf.plugins <dir>`, off by default |
| Fuzzer | `tools/fuzz` | FUZZ.md | ours only; allow-list `data/fuzz-allow.toml` |

## Port ledger convention

Every function that ports a vanilla method carries a doc line

```rust
/// port: BasePlayer.PlayerInit — <what differs, if anything>
```

`Type.Method` is the C# type and method (nested types dotted, e.g.
`TerrainHeightMapJobs.HeightMapData.GetHeight01`). One method per `/// port:` line: rsre reads only
a line's first, so `A / B` left `B` unported (`porttags lint` rejects it, `porttags fix-multi` splits
it). A fn porting several takes one line each; the first is its `#[hit]`/`#[port]` tag.
An overloaded method takes its parameter types touching the name: `/// port: WorldNetworking.SendWorldData(Connection)`.
`rsre ledger` resolves every tag and reports coverage and changed ports per update — see
`tools/rsre/README.md` § Port ledger. No macro, nothing to compile.

## Architecture

| Thread | Owns | Talks via |
|---|---|---|
| `rsf-net` | tokio current-thread runtime, rsf-raknet `ServerHandle` (Profile::RUST), addr↔`ConnId` map | std `mpsc` → sim (`NetEvent`); tokio unbounded ← sim (`NetCommand`) |
| `rsf-sim` | `Sim`: the bevy_ecs `World` and the schedule clock | blocks on the std channel until the next deadline or a packet |

The sim never sees a socket, a RakNet type or the wall clock: the loop hands `Sim::step(now,
events)` the time and returns commands, so unit tests are deterministic replays.

Schedules (`schedule/mod.rs`), every system chained in written order, single-threaded executor:

| Schedule | Rate | Systems |
|---|---|---|
| `Inbound` | every loop (= one frame, `SimTime::frame`): a packet, or `sim::SERVER_FPS` (240, `fps.limit`) after the last loop | `dispatch::on_network_message` (all events, arrival order) → `auth::auth_poll` → `antihack_frame` → `apply_pending_kicks` → … → `invokes::run_invokes` → `inventory_update` (the `InventoryUpdate` invoke) → … → `loot_tick` → `admission::gather_players_to_update` → `send_network_positions` → `admission::connected_players_update` → … → `invokes::run_late_invokes` → `group_pins::seed` → `update_network_groups` (the `UpdateNetworkGroup` invoke, per frame like vanilla's InvokeHandler; vehicles-handover § vehicles47) → `server_fall::update` (a vanilla invoke: first frame at or after its time, a respawn's delay-0 run in its own frame) → … |
| `Network` | `player.tickrate_sv` (16 Hz) | `refresh_protected_minutes` → `occlusion::update` → … |
| `Housekeeping` | 1 Hz | `kick_unresponsive` → `kick_auth_timed_out` → `log_status` → `spawn_tick` |

**Per-player updates** (`entity/admission.rs`, BasePlayer.ServerUpdateParallel /
GatherPlayersToUpdate / ConnectedPlayersUpdate): each frame admits a player once
`lastPlayerTick + serverTickInterval` has passed and pushes `lastPlayerTick` past now, so a player
updates every second interval (125 ms) at its own phase, drawn at its first update
(`Random.Range(0, interval)`, kept across a reconnect shorter than 100 intervals). An admitted
player runs UpdateSubscriptions before the frame's positions, then flushes its SnapshotQueue and
its update queue (vanilla's `networkQueue[Update]`: every `SendNetworkUpdate` — `NetworkDirty` —
joins the queue of each subscriber it `ShouldNetworkTo` at the frame's end; an entity in both
queues goes once), then EnterGame, then the metabolism of the alive ones already in game. So a
queued update reaches each viewer 0–125 ms later, at that viewer's phase;
`SendNetworkUpdateImmediate` (and Spawn's, incl. dropped items and world objects) goes at once.
The flush (`entity/entity_updates.rs`, `UsePlayerUpdateJobs` 3) gathers every admitted player's
pairs first, each kept only if it still `ShouldNetworkTo` the player (incl. the group
subscription; a held entity inherits its player's), then sends: a dependency chain whose every
entity has a valid network cache for that connection (`entity/net_cache.rs`: set by a cacheable
serialization, dropped by `SendNetworkUpdate[Immediate]` and group changes; never for players to
admins or their owner, cupboards, code locks, bags, turrets…) goes unordered (`num` 0xffffffff),
the rest ordered — so the first viewer to flush an update gets it ordered, later ones unordered.
A replay pins each user's phase per 10 s chunk (`rsf.pins` `update_phases_by_user`,
`tools/replay/src/phases.rs`: the peak of its `Entities` send times mod 125 ms; the phase drifts
against the tap clock, ~18 ms over 270 s in the M5 capture); before the pins' clock starts the
first update takes phase 0 (no draw), and once it starts such a player snaps onto its pinned grid
(a window's compressed rejoins). Tried and reverted (2026-11-17, research/gatherfarm-handover.md): a
join rephase from vanilla's EnterGame update (`enter_games_by_user`), and reading the chunk's
phase at the target time instead of now (moved updates at chunk edges in 4 regress entries).

Same instant ⇒ Inbound → Network → Housekeeping. A late fixed-rate run does not queue a backlog
(`FixedRate::due`). Iteration over players is sorted (by `ConnId` / `NetId`) wherever output order
depends on it. Per-frame work (invokes, the oven queue, the decay cycle, `InventoryUpdate`) runs
on the first frame after it is due, as vanilla's; before the 240 fps loop (2026-10-28) the sim
stepped only at packets and the 16 Hz Network runs, so it ran up to 62.5 ms late and the 5 s decay
ticks drifted (the M5 cupboard's upkeep payment, oven overflow drops, give → container updates).

Layers: `net` (transport bridge) → `conn` (connection entity, handshake, auth, Ready, World
request, housekeeping) → `entity` (net ids, groups, visibility grid, player, snapshots, ticks) →
`world` (map, heightmap, checksum, spawn). `entity` never imports `conn`; connections and
players are separate entities linked by `ConnId` (`Connections`, `SubscriberIndex`).

## Connection lifecycle (research/08 §3)

1. Transport connect → `Network.Server.OnNewConnection`: per-IP limit ("Too many connections from
   this IP"), `RequestUserInformation`.
2. `GiveUserInformation` → `ServerMgr.OnGiveUserInformation`: state must be Unconnected ("Invalid
   connection state"); decode (magic, empty username/token kicks as vanilla; empty OS and any read
   failure → "Invalid Packet: User Information"); protocol 2634 check with vanilla's two
   "Wrong Connection Protocol: … update required!" reasons; sanitize os/username/branch.
3. `ConnectionAuth.OnNewConnection`: "Invalid Token" (< 32 bytes), "Invalid SteamID",
   "Incompatible Version", then Auth_Steam (`conn/auth/routine.rs`, research/17 §1):
   `BeginAuthSession` refused → "Steam Auth Failed"; no ticket response in 30 s → "Steam Auth
   Timeout: No auth response"; banned/vacbanned/gamebanned → "Steam Auth: <status>"; other
   failures → "Steam Auth Failed"; `TimedOut` passes auth level 0 unless `server.strictauth_steam`.
   Every reject ends the Steam session; a disconnect ends it only if it was ok. `Connection.owner_id`
   = the licence owner. Responses for players already in kick "Steam: <Status>" (VAC/publisher bans
   announced once). `server.authtimeout` (60) kicks "Authentication Timed Out" (Housekeeping, 1 Hz).
   The provider (`Auth`: begin/end session, update user, poll responses) only talks to Steam:
   `+rsf.auth steam` (default; needs a `--features steam` build; Steamworks game server, anonymous logon, not advertised, shared
   query port so `net/query.rs` keeps A2S and the process binds only the game socket; needs a Steam
   install — not a running client — and steam_api64.dll, which `cargo run` puts on PATH; on Linux a steam build needs libsteam_api.so even for
   `dev` — `cargo run` sets the path, a direct launch needs it beside the binary (RUNPATH `$ORIGIN`, `build.rs`)) or `+rsf.auth dev` (`DevAuth`: every session an immediate OK — tests,
   replay, fuzz, capdiff, scripts; loopback only).
4. `ConnectionAuth.Approve`: "You are already connected as a player!", then (no queue in M1)
   `ServerMgr.JoinGame`: `Approved` {level, hostname, seed, size, checksum, encryption 0,
   levelUrl, levelTransfer, version `rsf#<ver>`, levelConfig "", nexusEndpoint, dnsEndpoint ""};
   `connected = true`. Empty strings are sent, not omitted: vanilla's pooled protos reset strings
   to "" (Approval.cs:71-93), and the capture has them.
5. `World` request (only with `server.leveltransfer`) → `WorldNetworking.SendWorldData`: prefabs
   100 per packet, then paths 10 per packet continuing the same message, last one Done; once.
6. `Ready` → `ServerMgr.ClientReady` (must be Welcoming) → `SpawnPlayerSleeping` or
   `SpawnNewPlayer` → `SendRespawnOptions` (RPC OnRespawnInformation, empty) → `ConsoleReplicatedVars`
   (`data/replicated.tsv`: vanilla's 249 in wire order with live values, from the capture).
7. `DisconnectReason` from the client, a transport disconnect, or a kick →
   `ServerMgr.OnDisconnected` → `BasePlayer.OnDisconnected` (a sleeper; dead: killed —
   docs/server/PERSISTENCE.md).

Unimplemented inbound types that vanilla handles (voice, EAC) are ignored; anything vanilla does
not handle kicks "Sent Unhandled Message". No flood limits yet. Client console commands
(`console::run`, names resolved as `ConsoleSystem.BuildCommand`, arguments `console_args`):
`craft.*`, `inventory.endloot` (ServerUserVar); for admins (auth level 1 moderator / 2 owner from
ServerUsers, connected; moderation commands: docs/server/ADMIN.md)
`global.teleportpos` and `inventory.give/giveid/giveto/giveall` (`conn/give.rs`: `note.inv`,
`Chat.BroadcastPlayerAction`, `ReplyWith` errors); from a non-admin they reply nothing
(PermissionDenied). Every `[ServerVar]` variable (`conn/convars.rs`, values from
`<rsf.truth>/convars.json` `current`: 509 of 509 the botfarm queried equal vanilla's) answers an
admin with `name: "value"` after an optional set (typed parse and print; RconOnly ones answer
nothing); the stability/decay/upkeep/occlusion groups the server reads are applied live, the rest
only change the reply (replicated vars are not re-broadcast). `AdminUI_*` (admin-panel JSON) and
other commands are logged and ignored.

Mission valid states (`notify/missions.rs`): EnterGame and the RPC run
`PlayerRequestedValidStatesUpdate` — a running queue waits, a request 3 s after the last queue
start runs one (answered one frame later to waiters awake and connected), else the table goes out
at once. The providers (monument `NPCMissionProvider`s, not spawned) and validity are not ported:
the botfarm replay pins vanilla's first list (`rsf.pins` `missions`); without it nothing is sent.

Contacts (`notify/contacts.rs`, `contacts_seen.rs`; `RelationshipManager`): each frame every
connected player whose last update is ≥ 1 s old runs `UpdateAcquaintancesFor` — connected,
alive, awake players within 10 m get an entry; one it sees (occlusion frame cache, then
`IsPlayerVisibleToUs`'s two-way rays) gains `ceil(age)` acquaintance weight up to 60 (none in a
safe zone), asking `CLIENT_DoMugshot` when calm, facing (dot ≥ 0.6) and no mugshot is stored. A
player killed by a player makes the killer its enemy (a suicide adds a self entry). Contact RPCs
(`notify::contacts_rpc`): `SERVER_ChangeRelationship` (entry made first, even for oneself; type 0
forgets), `SERVER_UpdatePlayerNote`, `SERVER_SendFreshContacts`; looting a sleeping/incapacitated
player makes it an acquaintance, then `SetSeen`. Relations keep .NET `Dictionary` order (a
forgotten slot is refilled first, `contacts_list`). Changed owners are sent their list
(`CLIENT_RecieveLocalRelationships`) by the manager's 5 s `SendRelationships` invoke; replays pin
its phase (`rsf.pins` `contacts_phase`). Relations load from the manager's save record — gotcha: a
botfarm window's save carries earlier scenarios' acquaintances, most at the cap; without them every
nearby bot pair restarts and is re-sent every 5 s. Not ported: reputation, teams, mugshot uploads
(`SERVER_ReceiveMugshot`), eviction at 128 contacts, `wipecontacts`. A seen contact's saved `timeSinceSeen` is
vanilla's `realtimeSinceStartup` read mid-frame (two contacts of one update differ by ~0.3 ms):
captures after 2026-11-10 record each write (`notify::contacts_clock`, PERSISTENCE.md). batch-3 (2026-10-30): 111 relationship
sends vs vanilla's 110 (missing keys 47 → 0, 16 extra: a send one 5 s cycle early or late), 80
mugshot requests vs 47 (all extra; gates not yet traced).

Voice (`conn/voice.rs`): `VoiceData` up to `maxpacketsize_voicedata` (8096) goes to every
connection within 100 m of the speaker (+50 with `VoiceRangeBoost`), the speaker's own included,
as `VoiceData(net id, bytes)` at Immediate priority (BasePlayer.OnReceivedVoice). Not ported:
spectators, invisible players, ComputerStation listeners, telephones, NPC noise. Listeners come
from the PlayerGrid (`entity/player_grid.rs`), whose cell lags a respawn until the next move.

## Join order (what a client receives)

ClientReady tries `SpawnPlayerSleeping` (that user's sleeper, `persist::sleeper`: PlayerInit,
then the inventory snapshot), else `SpawnNewPlayer` (`entity/respawn.rs`), as
vanilla's real-client join in out/tap/25675327-realclient:

```
RequestUserInformation, Approved, [World × n]
GroupEnter 1, GroupEnter 0                 PlayerInit of a dead player: Limbo + its near ring
Entities(own, dead, Connected|ReceivingSnapshot 264, modelState 4, createdThisFrame)
[Entities(net_global)]                     only if ClientReady.globalNetworking (real client: no)
RPC StartLoading                           end of PlayerInit
GroupEnter × 229, GroupChange(own)         Respawn → RespawnAt → UpdateNetworkGroup out of Limbo
Entities(own, alive, |Sleeping|ServerFall 262424, modelState 12)   RespawnAt's immediate update
RPC StartLoading                           end of RespawnAt
RPC OnRespawnInformation                   ClientReady: SendRespawnOptions
ConsoleReplicatedVars                      end of ClientReady
--- next Network run ---
GroupLeave 1, GroupDestroy 1, GroupEnter × 564   UpdateSubscriptions (far ring r 8)
Entities × (members of those groups)       SnapshotQueue (1024/run while loading, 512 after)
RPC FinishLoading, ReceiveFogOfWarImages(32 × 0), CLIENT_SetPetPrefabID(0, 0),
RPC ForceViewAnglesTo(transform.forward)   EnterGame once the queue is empty; spawn yaw is random
RPC UpdateRichPresenceState(1)             first UpdateTimeCategory of the life (`life_story.rs`; queued by the first frame after RespawnAt, run after the players' updates)
EntityPosition(own)                        ServerFall lands → MovePosition → SendNetworkUpdate_Position
--- next Network run ---
Entities(own, Connected|Sleeping 272)      EnterGame's and ServerFall's flag changes (queued)
```

The new player spawns asleep, as vanilla's does (RespawnAt → StartSleeping); a just-pressed
fire/jump/duck wakes it (`EndSleeping` + immediate update, BasePlayer.OnReceiveTick). Gotcha:
vanilla's dead body briefly sits in the spawn cell (Spawn, OnNetworkLimitEnd) before PlayerInit
moves it to Limbo; M1 spawns it straight into Limbo, so no other player ever sees it.
Ticks: nothing moves while ReceivingSnapshot or dead. A client's first tick is a full
`Serialize` (null `lastSentTick`, PlayerTick.WriteToStreamDelta), later ones deltas.

## Client→server RPCs (`entity/rpc_server.rs`)

ServerMgr.OnRPCMessage: unknown target entity → dropped; a short header, or a short read in
the generated conditionals (`InputValidation`), → kick "Invalid Packet: RPC Message"; anything
the handler throws → kick "RPC Error in <Method>" (`rpc_router::on_rpc_message` names a port's
read failure after the RPC). Reads follow `NetRead` (`rsf_net::NetReader::game_*`): a fixed-size
read, a length prefix or a varint past the end throws; an empty/oversized/overrunning string is
"", an unfit blob null, a proto stops at a 0 key and ignores the rest. `async` handlers (clans,
reports, app pairing) only log their exceptions: no kick.

`rpc_surface/` (from `data/surface/<build>/surface.json`, `rsre surface`) resolves a call to its
declaring class (the target's type chain, then a player's PlayerInventory/SteamInventory
components) and runs its conditionals in the generated order (CallsPerSecond first,
InputValidation's reads included). A call no port takes still gets them, then its handler's
leading static reads (`dispatch::unported`): one that throws kicks as above. Reads a return can
precede (surface `guarded`: not mounted, not admin, wounded, …) count only when that early
return is ported in `rpc_surface::prologue`; otherwise no kick.

On the sender's own player (`FromOwner`):

| RPC (real client, both captures) | M1 |
|---|---|
| RequestRespawnInformation | CallsPerSecond(1) → SendRespawnOptions (OnRespawnInformation, empty) |
| Server_RequestMarkers | CallsPerSecond(1) → Client_ReceiveMarkers(empty MapNoteList) |
| ClientLoadingComplete | no-op (never transfer-protected) |
| ClientKeepConnectionAlive | refreshes `lastTickTime` |
| OnPlayerLanded(f32) | read (bad args kick, as vanilla); fall damage TODO |
| RPC_StartClimb (any player's, for the sender) | InputValidation; a relative point on a missing entity throws (kick); unmounted → nothing; the climb TODO (`vehicle::climb`) |
| Paste (CopyPasteEntity, admin) | no paste data → "Pasted 0 entities" echo, as vanilla's caught NRE; pasting TODO (`admin::paste`) |
| RPC_OpenFuelWithKeycode, RPC_TryMountWithKeycode (ModularCar), RPC_TryOpenWithKeycode (its storage modules) | car code locks not modelled: CodeEntryFailed to the car's group (`vehicle::keycode`) |
| RequestServerEmoji | CallsPerSecond(1); no server emoji → no reply |
| PlayerAttack, Pickup, RPC_OpenLoot, MoveItem from loot | M2 W5, `rpc_router.rs` — see GATHER.md |
| CLProject, StartReload, Reload, SwitchAmmoTo, ToggleFireMode (guns); OnProjectileUpdate/Ricochet/Attack | M4 W2, `guns/` — see COMBAT.md |
| BowReload, CLProject (melee throws), DoThrow, DoDrop, SV_Launch, RPC_Pickup (duds) | M5 W2, `weapons/` — see COMBAT.md |
| BroadcastSignalFromClient | CallsPerSecond(`server.maxpacketspersecond_rpc_signal` 30) → SignalFromServerEx(signal, arg, sender userid) to the group |
| Ignite / Extinguish on a torch | `ToggleableLightWeapon` — see GATHER.md § Melee |
| Server_CancelGesture | CallsPerSecond(10) → Client_RemoteCancelledGesture to the group (`notify::gesture`; also on every disconnect; nothing starts a gesture yet) |
| Server_RequestValidMissionsUpdate | CallsPerSecond(1) → `BaseMission.PlayerRequestedValidStatesUpdate` (`notify::missions`, below) |
| SV_RequestFile (any entity) | `ServerFileRequestQueue` byte budget; no FileStorage, so only `respondIfNotFound` gets an empty file on its response RPC (`entity::file_request`) |
| UpdateSteamInventory, Ignite (other targets) | ignored, logged once |
| anything else | conditionals + leading reads (`rpc_surface::dispatch::unported`), then ignored, logged once by id |

## World

`world::map::load`: `rsf-map` parses the `.map`; the seed comes from the vanilla file name
`proceduralmap.<size>.<seed>.<save protocol>.map` (a disagreeing `server.seed` or a file name size
that differs from `WorldData.size` is an error). `World.Checksum` is ported
(`WorldSerialization.Hash` + `Checksum`: id LE + top three bytes of each transform float, MD5).
Heights: `HeightMapData.GetHeight01` bilinear over the shorts × `3.051944e-5`, × 1000 − 500,
each statement in double and narrowed once as Mono runs it (bit-exact to vanilla's
`GetHeight`; per-op f32 was 15 ulps off at a scenario spawn, 2026-11-12).
The −500 is inferred: vanilla 1000/12345's height layer spans −50..+51 m, the same range as its
prefabs' y, and the median |decor y − terrain| over its 685 Decor prefabs is 0.49 m (ignored
test). Our checksum for that map is `7e32b7168bfb0b5e447f87c0ca126e7d` (unverified, see below).

`FindSpawnPoint` (M1 subset): square rings of 8 m out from `rsf.spawn` to the first terrain above
1 m, standing on the ground (vanilla's final down-raycast). No SpawnHandler/tags yet.

Test map: `out/maps/proceduralmap.1000.12345.289.map`, vanilla's own (staging-25675327 `server\mapx-1000-12345-…`).
Unit and integration tests use `testing::synthetic_map` (vanilla container, one stored LZ4Stream
chunk, a 65² sloped heightmap, two prefabs, one path).

### Safe zones

`world::safe_zones`: `TriggerSafeZone.allSafeZones` from truth `safezones.<size>.<seed>.json`
(1000/12345: the fishing village sphere). `world::safe_zone_trigger`: membership of players and
vehicles (monument zones' `interestLayers` = Vehicle World + Player Server, from
`rsf-assets-scan --behaviour TriggerSafeZone`), each physics step's trigger contacts
(`trigger_overlap`, not a query: no transform sync, as TriggerParent and hurt triggers), applied
a step late like `parent::trigger`, stored on `Player::safe_zones` / `Vehicle::safe_zones`;
`in_safe_zone` = `BaseEntity.InSafeZone` (plus `PassesHeightChecks`). BaseNPC2's bounds form:
`safe_zones::is_bounds_inside`. Wired: patrol heli new targets, Bradley targets, the sub's
torpedo (driver), the attack heli's gunner view and `Reserved10` (re-evaluated on a safe zone
enter/leave only), `BaseHelicopter.OnDied` fireballs. Not ported: `TriggerSafeZoneOverride` combat zones, the player-side effects
(sleeper `ScheduledDeath`, hostile timers, weapon rules). The truth fields `position`,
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

Deferred (uid reserved, not spawned), from the 1000/12345 save (`tools/map-sav.ps1`, 989
records, 916 restored; animals (BaseNPC2) are restored since, docs/server/ANIMALS.md, and
vehicles but horses since, docs/server/VEHICLES.md, and the 4 saved NPCs (shopkeepers, mission
providers) since, docs/server/NPCS.md): ridable horses, hot air
balloon 1, HackableLockedCrate 2 (rigidbody), and the children of those (saddles). Vanilla collectibles (hemp etc.) are not in a save: SpawnHandler respawns them
(not ported). Check: `tests::vanilla_world` (ignored; out/m2, out/tap/m2-vanilla from
`tools/tap-client-run.ps1`, out/tap/m2-spectator from `tools/tap-run.ps1 -Seed 12345 -Save …`):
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
Mono's unstable `List.Sort` (`math/dotnet_sort.rs`), the first undeployed one per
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

## Tests

Every rsf-server test lives under `tests/`, none in `src/`: the lib has `test = false`, so an edit
compiles the lib once, shared by `build` and `test`, plus the small test crates. Run them with
`cargo test --profile sim --no-default-features -p rsf-server` (without `steam` the lib is the same
unit as replay's). `tests/server/` is one target: `tests/server/tests/` holds the harness tests,
whose `crate::<module>` paths reach the lib through `main.rs`'s `use rsf_server::*`, and
`tests/server/unit/<a>_<b>.rs` holds the unit tests of `src/<a>/<b>.rs`. A test reaches the lib only
through `pub` items, so a new test makes what it needs `pub`; never add `#[cfg(test)]` to the lib.
Filter: `--test server <name>`.

`tests/server/tests/` — tests through a headless harness (`harness.rs`: feed
`NetEvent`s at explicit times, decode the `NetCommand`s) per system: handshake, join order and
owner snapshot, client RPCs, visibility, movement/broadcast rate/group switch, disconnect/kick/shutdown/timeout,
world (load, height, checksum, spawn, World batching), schedule. Plus `tests/loopback.rs`: the
real `RunningServer` on 127.0.0.1:0 and a raw rsf-raknet client doing the handshake, and
`tests/two_clients.rs` (the M1 CI test, ~4 s): two DevAuth rsf-clients join, wake, A walks 5 m,
each sees the other's player and B sees A's EntityPositions move.
`-- --ignored` adds the vanilla map and vanilla snapshot checks (need
`out/`). Vanilla parity of a whole join: `pwsh -File tools/capdiff-run.ps1` (docs/net/CAPDIFF.md).

## Open questions

- `World.Checksum`: vanilla's Approved for 1000/12345 (out/tap/m2-vanilla) carries
  `7e32b7168bfb0b5e447f87c0ca126e7d`, ours — verified, although every vanilla generation of the
  map writes a different `.map` file hash.
- Gametag compression (`ServerTagCompressor`) is not in the decompile; A2S sends the tags plain.
