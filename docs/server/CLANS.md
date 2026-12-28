# Clans

`crates/rsf-server/src/clans/`: vanilla's `ClanManager` with its local backend. Citations: build
26139947 — `Assembly-CSharp/` ClanManager.cs, ClanChangeTracker.cs, ClanInfoExtensions.cs,
ClanLogExtensions.cs, ClanInvitationExtensions.cs, ClanLeaderboardExtensions.cs, ConVar/Clan.cs,
BasePlayer.cs (`CanModifyClan`, `LoadClanInfo`, `UpdateClanLastSeen`), ServerMgr.cs
(`ClientReady`), Bootstrap.cs; `Rust.Clans/` (ClanValidator, ClanResult, IClanBackend) and
`Rust.Clans.Local/` (LocalClanBackend, LocalClan, LocalClanDatabase). Those two assemblies are not
in rsre's default set: decompile them with `ilspycmd -p` into `out/decomp/<build>/src/` (with
`DOTNET_ROLL_FORWARD=Major`).

## Storage

Vanilla keeps clans out of the `.sav`: `LocalClanDatabase` is SQLite, `server/<identity>/clans.289.db`
(exclusive lock, WAL). The save holds only the manager's `backendType`, and a player's `clanId` is
network-only. Ours runs the same tables and queries through `rusqlite` (bundled SQLite), so clan
ids (`AUTOINCREMENT`; a rolled-back create uses none), role ids and ranks (`MAX + 1`), list order
(members by rank then join time, logs newest first, invites oldest first) and constraint results
(`DuplicateName` = unique 2067, `RoleNotEmpty` = foreign key 787) come out as vanilla's, and either
server opens the other's file.

| Setting | Effect |
|---|---|
| default | `clans.289.db` beside the cfg dir (`server/<identity>/`) |
| `+rsf.cfgdir none` (tools, replays) | in memory |
| `+rsf.clans <path\|none>` | that file / memory |
| `+rsf.clans.seed <db>` | memory, starting from a read-only copy of a vanilla database |
| `clan.enabled`, `clan.editsrequireclantable`, `clan.maxmembercount` | as vanilla's convars |

Timestamps (`ClanUtility.Timestamp`, Unix ms) come from the save clock (`Persist::epoch0` + sim
time), so lockstep replays with `rsf.epoch` are reproducible. One op stamps every row with one
value; vanilla reads the clock per statement (1–2 ms apart), and a replay takes its recorded reads (`Db::stamp`, docs/net/TAP-CLOCKS.md).

## RPCs

All 21 `Server_*` handlers: surface.json's `CallsPerSecond(3)` first, then (but for
`Server_GetClanMetadata`) nothing without a backend. Each is `async` in vanilla: a short read
or database exception is logged ("Attempted to read past the end of the BufferStream" in its
`vanilla.log`) and answered with nothing — never a kick. Replies are `Client_ReceiveActionResult`
(`ClanActionResult {requestId, result = ClanResult ordinal, hasClanInfo, clanInfo}`; the logo
only for GetClan and SetLogo), preceded by `Client_ReceiveClanLogs` / `…ScoreEvents` /
`…Invitations` / `…Leaderboard` where vanilla sends them. Edits need `CanModifyClan` (else
`CantModifyClanHere`, 20); leaving (`Server_Kick` of oneself) does not.

The change tracker's events are handled on the manager's `InvokeRandomized(HandleEvents, 1,
0.25, 0.1)`: `Client_CurrentClanChanged` to a changed clan's online members and to a player whose
membership changed (with an immediate network update for `clanId`), `Client_ReceiveClanInvitation`
to an invitee.

## Players

`LoadClanInfo` on ClientReady and for disconnected sleepers at boot sets `clanId`; it is written
to network snapshots only. `UpdateClanLastSeen` runs on connect, on disconnect and every 300 ± 60 s
while awake; it writes `members.seen` and, as vanilla, does not refresh the cached clan.

## Determinism

bevy query order depends on archetypes, so players' `clanId` and pending last-seen invokes live in
maps on the `Clans` resource, not as components (a first insert moves the player to a new
archetype and reorders other queries: netvis-reconnect diverged that way). The invokes' jitter
(`HandleEvents` every 0.25 s from boot, `UpdateClanLastSeen`) draws from a private generator in
`Clans`, not `SimRng`: vanilla's draws come from Unity's shared `Random`, but they are not recorded,
so drawing them from `SimRng` would shift every later unrecorded draw (wounded time, loot, …) in
replays and tests. Where lockstep's `InvokeHandler` exists (det and other lockstep runs, free-clock fresh boots),
HandleEvents is vanilla's start-list invoke on it instead (`HANDLE_EVENTS`, the census's delegate name):
its jitter draws from the shared stream in vanilla's order. A loaded world gets it from
`determinism::start` TABLE, and a fresh one after CreateImportantEntities. Window replays have no
handler and keep the private generator.

## Replays

The botfarm copies vanilla's `clans.289.db` (+ `-wal`) beside `window.sav` as `window.clans.db`;
the replay seeds ours from it when present, and `regress pin` keeps it. Windows recorded before
that (hunt-4, hunt-5) have none: seed by hand with `--server '+rsf.clans.seed <db>'`. Without the
seed, a window where the bots' clan already exists diverges (vanilla `DuplicateName`, ours a new
clan; vanilla's member gets logs, ours `NotFound`). Pins: `clans-results-s33`, `clans-roles-s18`
(hunt-4, hand-seeded).

## Not ported

- `TriggerClanModify`: the clan table's trigger collider is in neither truth nor the bakes, so with
  `clan.editsrequireclantable` (the default) no edit passes `CanModifyClan`. Extracting it needs a
  trigger-collider pass in placebake for `clantable.*.prefab`.
- Clan score events (`AddClanScore` from crates, heli, Bradley, …), the score achievements, the
  clan chat history (`_chatHistory`, 20 entries: no scrollback RPC; `clansay` itself is ported,
  `chat.rs`: queued, sent on the next `HandleEvents`), companion broadcasts, MOTD push notifications, the Nexus backend,
  `LoadClanInfo`'s retry after a backend error.
