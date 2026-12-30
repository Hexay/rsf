# rsf-server — threads, connections, join, RPCs

Reference half of docs/server/SERVER.md (settings, Subsystem index, port ledger and tests live there).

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
| `Inbound` | every loop (= one frame, `SimTime::frame`): live, 240 per second (`fps.limit`), packets and timers waiting for the next (`Sim::live_frame`); a replay's free clock also steps on each packet and timer | `dispatch::on_network_message` (all events, arrival order) → `auth::auth_poll` → `antihack_frame` → `apply_pending_kicks` → … → `run_due_updates` (the `InventoryUpdate` invoke; under lockstep the InvokeHandler runs it) → … → `loot_tick` → `admission::gather_players_to_update` → `send_network_positions` → `admission::connected_players_update` → … → `invokes::run_late_invokes` → `group_pins::seed` → `update_network_groups` (the `UpdateNetworkGroup` invoke, per frame like vanilla's InvokeHandler) → `server_fall::update` (a vanilla invoke: first frame at or after its time, a respawn's delay-0 run in its own frame) → … |
| `Network` | `player.tickrate_sv` (16 Hz) | `refresh_protected_minutes` → `occlusion::update` → … |
| `Housekeeping` | 1 Hz | `kick_unresponsive` → `kick_auth_timed_out` → `log_status` → `spawn_tick` |

`DoHeartbeat` (used-up items' `DoRemoves`) has its own 1 s timer from the server's start (`sim::heartbeat`)
and runs in `Inbound` (`item::removes::heartbeat_slot`), not in `Housekeeping`.

### Per-player updates

`entity/admission.rs` (BasePlayer.ServerUpdateParallel /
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
`tools/replay/src/phases.rs`: the early edge of the peak of its `Entities` send times mod 125 ms; the phase drifts
against the tap clock, ~18 ms over 270 s in the M5 capture); before the pins' clock starts the
first update takes phase 0 (no draw), and once it starts such a player snaps onto its pinned grid
(a window's compressed rejoins). Tried and reverted (side branch fix-snaporder-frames): running
the update at a send frame on the phase, matched by time (a 4 ms window) or by `sf`/`stt` identity;
an update with nothing queued sends nothing (frames-herd-r9: 219 send frames for 522 updates), so
only the gather tap's records give the admitted frames. Tried and reverted: a join
rephase from vanilla's EnterGame update (`enter_games_by_user`), and reading the chunk's phase at
the target time instead of now (moved updates at chunk edges).

Same instant ⇒ Inbound → Network → Housekeeping. A late fixed-rate run does not queue a backlog
(`FixedRate::due`). Iteration over players is sorted (by `ConnId` / `NetId`) wherever output order
depends on it. Per-frame work (invokes, the oven queue, the decay cycle, `InventoryUpdate`) runs
on the first frame after it is due, as vanilla's.

Layers: `net` (transport bridge) → `conn` (connection entity, handshake, auth, Ready, World
request, housekeeping) → `entity` (net ids, groups, visibility grid, player, snapshots, ticks) →
`world` (map, heightmap, checksum, spawn). `entity` never imports `conn`; connections and
players are separate entities linked by `ConnId` (`Connections`, `SubscriberIndex`).

## Connection lifecycle (research/08 §3)

1. Transport connect → `Network.Server.OnNewConnection`: per-IP limit ("Too many connections from
   this IP"), `RequestUserInformation`.
2. `GiveUserInformation` → `ServerMgr.OnGiveUserInformation`: state must be Unconnected ("Invalid
   connection state"); decode (magic, empty username/token kicks as vanilla; empty OS and any read
   failure → "Invalid Packet: User Information"); protocol check (`rsf_net::PROTOCOL`) with vanilla's two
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
   (`crates/rsf-server/data/replicated.tsv`: vanilla's 249 in wire order with live values, from the capture).
7. `DisconnectReason` from the client, a transport disconnect, or a kick →
   `ServerMgr.OnDisconnected` → `BasePlayer.OnDisconnected` (a sleeper; dead: killed —
   docs/server/PERSISTENCE.md).

Unimplemented inbound types that vanilla handles (voice, EAC) are ignored; anything vanilla does
not handle kicks "Sent Unhandled Message". No flood limits yet.

### Client console commands

`console::run`, names resolved as `ConsoleSystem.BuildCommand`, arguments `console_args`:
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

### Missions

Mission valid states (`notify/missions.rs`): EnterGame and the RPC run
`PlayerRequestedValidStatesUpdate` — a running queue waits, a request 3 s after the last queue
start runs one (answered to waiters awake and connected when it ends: the same frame under lockstep,
else one later), else the table goes out at once. The providers are the saved monument NPCs. A
mission's validity comes from missions.json, or from the pins (`rsf.pins` `missions`, the replay's
first recorded list), or from its position generators (`notify/mission_positions.rs`,
`world_position_generator.rs`; they draw). Those need positiongenerators.json,
`missionpoints.<size>.<seed>.json` and `monuments.<size>.<seed>.json`. Dive sites' mission points are
the live entities'. World-reading objectives (deep sea) aren't ported: such a mission counts as valid.

### Contacts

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
newer captures record each write (`notify::contacts_clock`, PERSISTENCE.md). Mugshot request gates are not yet traced
(ours sends extra `CLIENT_DoMugshot`s).

### Voice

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
RPC StartLoading, ReceiveCargoPatrolPath   end of PlayerInit (the path needs the world's cargo dump)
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
| RPC_OpenFuelWithKeycode, RPC_TryMountWithKeycode (ModularCar), RPC_TryOpenWithKeycode (its storage modules) | the car's code lock (`vehicle::modular_car::lock`): a refused code sends CodeEntryFailed to the car's group (`vehicle::keycode`) |
| RPC_DestroyLock (VehicleModuleSeating) | a wrecked cockpit's lock off (`vehicle::keycode`). The lift's three lock RPCs (ModularCarGarage) wait for the lift: its occupant is `rsf_io::garage` state, not wired |
| RequestServerEmoji | CallsPerSecond(1); no server emoji → no reply |
| PlayerAttack, Pickup, RPC_OpenLoot, MoveItem from loot | M2 W5, `rpc_router.rs` — see GATHER.md |
| CLProject, StartReload, Reload, SwitchAmmoTo, ToggleFireMode (guns); OnProjectileUpdate/Ricochet/Attack | M4 W2, `guns/` — see COMBAT-GUNS.md |
| BowReload, CLProject (melee throws), DoThrow, DoDrop, SV_Launch, RPC_Pickup (duds) | M5 W2, `weapons/` — see COMBAT-GUNS.md, COMBAT.md § Explosives |
| BroadcastSignalFromClient | CallsPerSecond(`server.maxpacketspersecond_rpc_signal` 30) → SignalFromServerEx(signal, arg, sender userid) to the group |
| Ignite / Extinguish on a torch | `ToggleableLightWeapon` — see GATHER.md § Melee |
| Server_CancelGesture | CallsPerSecond(10) → Client_RemoteCancelledGesture to the group (`notify::gesture`; also on every disconnect; nothing starts a gesture yet) |
| Server_RequestValidMissionsUpdate | CallsPerSecond(1) → `BaseMission.PlayerRequestedValidStatesUpdate` (`notify::missions`, § Missions) |
| SV_RequestFile (any entity) | `ServerFileRequestQueue` byte budget; the file on its response RPC, a missing one empty and only with `respondIfNotFound` (`entity::file_request`, `entity::file_storage`) |
| UpdateSteamInventory, Ignite (other targets) | ignored, logged once |
| anything else | conditionals + leading reads (`rpc_surface::dispatch::unported`), then ignored, logged once by id |

Open: gametag compression (`ServerTagCompressor`) is not in the decompile; A2S sends the tags plain.
