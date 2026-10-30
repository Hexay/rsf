# 17 — Auth, ServerUsers, Moderation (vanilla build 26139947)

Paths relative to `out/decomp/26139947/src/` unless prefixed `platform/` (= `out/decomp/platform/`, decompiled from build **25675327** — Rust.Platform.Steam is not in the 26139947 decomp; re-verify if it matters).

## 0. Pre-auth (ServerMgr.OnGiveUserInformation, ServerMgr.cs:531-604)
Kick strings, in order: state≠0 "Invalid connection state" → first byte ≠228 "Invalid Connection Protocol" → read userid u64, protocol u32, os str(128), username str → empty os throws (caught upstream) → empty username "Invalid Username" (also after replacing \n\r\t with spaces and trimming) → optional branch str(128) if ≥4 bytes unread; branch not allowed and not dev → "Wrong Client Branch: Staging clients can't join release servers!" → protocol>2635 "Wrong Connection Protocol: Server update required!" / <2635 "...Client update required!" → token = BytesWithSize(512); empty → "Invalid Token" → anticheatId StringRaw(128), anticheatToken StringRaw(2048), clientChangeset i32, clientBuildTime i64, language str → `auth.OnNewConnection`.

## 1. ConnectionAuth (ConnectionAuth.cs)
- `Reject(conn, public, private=null)` :39-44 — log "Rejecting connection - …", `Net.sv.Kick(conn, public)`, remove from m_AuthConnection.
- `Approve` :51-55 → remove + `connectionQueue.Join`.
- `OnNewConnection` :57-104 (sync, in order):
  1. `connected=false`; token null or <32 bytes → "Invalid Token"
  2. userid==0 → "Invalid SteamID"
  3. protocol≠2635 → developers are logged and let through, others get "Incompatible Version"
  4. `ServerUsers.Is(Banned)` → "You are banned from this server" + (expiry>0 ? " for "+FormatSecondsLong(expiry-now) : "") + " (" + (notes ?? "no reason given") + ")"
  5. Moderator → authLevel=1; Owner → 2; DeveloperList → 3 (later checks override earlier ones)
  6. add to m_AuthConnection, start coroutine.
- `AuthorisationRoutine` :106-131: Auth_Steam → Auth_EAC → Auth_CentralizedBans → Auth_Nexus → Auth_PremiumServer (each returns early if `!active || rejected`). Then rejected/inactive → stop; `IsAuthed` (BasePlayer exists or already joining/queued) → "You are already connected as a player!"; authLevel==0 and manifest `ClientVersions[branch]` {Changeset, Timestamp} newer than the client → "Client update required. Close Rust and apply update from Steam." (release) / "...Apply \"Rust - Staging Branch\" update from Steam." (main) / "...(<branch> beta)..." (:134-175; cache refreshed every 10 s); → Approve.
- `Connection.isAuthenticated` = all five authStatus* == "ok" (Facepunch.Network/Network/Connection.cs:229-239). `trusted = isAuthenticated` (Network/BaseNetwork.cs:533,556).
- Global timeout: `server.authtimeout`=60 (ConVar/Server.cs:370); DoTick kicks unauthenticated connections after N s with "Authentication Timed Out" (ServerMgr.cs:1695-1701).
- Disconnect (ServerMgr.OnDisconnected :1894-1916): remove from auth list; **EndAuthSession only if authStatusSteam=="ok"**; EAC OnLeaveGame; Nexus Logout if nexus ok.

### Auth_Steam (Auth_Steam.cs)
- `PlatformService.BeginPlayerSession(userid, token)` → `SteamServer.BeginAuthSession(bytes, steamid)`; true only if BeginAuthResult==OK (platform/steam/.../SteamPlatform.cs:135-138; platform/SteamServer.cs:395-405). False → "Steam Auth Failed" (no EndSession).
- Adds to waitingList; polls each frame **up to 30 s (hard-coded)** for authStatusSteam (:25-31).
- Outcomes (:32-63): empty → "Steam Auth Timeout: No auth response"; "banned"/"gamebanned"/"vacbanned" → "Steam Auth: <status>"; other non-"ok" → public "Steam Auth Failed", private "Steam Auth Error: <AuthResponse>". Every reject → EndPlayerSession. OK → `UpdatePlayerSession(userid, name)` → `BUpdateUserData(id, name, 0)`; name is `RandomUsernames.Get(...)` when `server.censorplayerlist` (default true, Server.cs:392).
- `ValidateConnecting(steamid, owner, resp)` :67-102 (from callback): sets `connection.ownerid=owner`; owner OR user Banned → "banned"; OK→"ok"; VACBanned→"vacbanned"; PublisherBanned→"gamebanned"; TimedOut and !strictauth_steam and authLevel==0 and os≠"editor" → warning + "ok"; else `resp.ToString()`.
- AuthResponse remap (SteamPlatform.cs:224-238): OK, VACBanned, PublisherIssuedBan→PublisherBanned, VACCheckTimedOut→TimedOut, AuthTicketCanceled, AuthTicketInvalidAlreadyUsed→AuthTicketAlreadyUsed, AuthTicketInvalid→InvalidAuthSession, AuthTicketNetworkIdentityFailure→NetworkIdentityFailure, anything else→Invalid. Hook path: RustPlatformHooks.AuthSessionValidated (RustPlatformHooks.cs:57-61) → ServerMgr.OnValidateAuthTicketResponse.
- Callbacks for already-connected players (ServerMgr.cs:840-871): OK → warn only; TimedOut → ignore; VAC/Publisher → once per id broadcast `chat.add 2 0 "<color=#fff>SERVER</color> Kicking <name> (banned by anticheat)"`; otherwise set authStatusSteam and Kick "Steam: <Status>" (e.g. AuthTicketCanceled when the client quits Steam).

### Auth_EAC (Auth_EAC.cs; EACServer.cs)
- Optional per-player sysconfig fetch (10 s timeout) when `usePerPlayerRequiredSystemConfig`; then `EACServer.OnJoinGame`; waits (no timeout of its own — relies on authtimeout) until authStatusEAC is set.
- Insecure (or editor): OnJoinGame marks local+remote complete immediately → "ok" (EACServer.cs:411-415). Secure but no EOS Interface → returns without setting a status → stalls until "Authentication Timed Out" (:379-382).
- "ok" comes at LocalAuthComplete if !strictauth_eac (default false), else at RemoteAuthComplete (:126-142). Kicks: "EAC: Verify ID token <code>", "EAC: Verify ID token account mismatch with A != B" (:163-179, gated by `server.anticheattoken`=true); RemovePlayer → "EAC: <details>"; Perm/Temp ban → chat broadcast as above; Perm also runs `Entity.DeleteBy(userid)` (:225-246). EOS session init: anticheatid/key, Log.EAC.txt, RegisterTimeoutSeconds 20 (:274-307). Admin flag goes to EAC when authLevel≠0 (:403).

### Auth_CentralizedBans (Auth_CentralizedBans.cs)
- Skipped ("ok") unless `server.bansServerEndpoint` starts with http; appends "/" unless it ends in "/" or "=". GET endpoint+ownerid first (if ≠userid) → "banned_account_owner", then endpoint+userid. Timeout `bansServerTimeout`=5; `bansServerFailureMode`=0 (1 = reject on errors: "Centralized Ban Error: Network Error|Server Error|SteamID Mismatch|Malformed Response").
- 404 = not banned (also clears chat mute). JSON {steamId, reason, expiryDate, isMute}; expired → allow; isMute → set PlayerState chatMuted/expiry and allow; else "You are banned from this server[ for X] (reason)" (:69-157). Reject also EndPlayerSession.

### Nexus / Premium
- Auth_Nexus: "ok" if Nexus not started; otherwise login/redirect ("Nexus login failure", "Redirecting to another zone...", "Nexus spawn - …") (Auth_Nexus.cs:18-104).
- Auth_PremiumServer: "ok" unless `server.premium`; rejects "Failed to validate premium status: …" or the FailReason (Auth_PremiumServer.cs:16-41). Bug: the faulted path writes authStatusNexus instead.

## 2. Steam server init
- ServerMgr.OpenConnection (ServerMgr.cs:673-711): copies sv.ip/port/encryption from convars; `-insecure` → secure=false and encryption clamped to 0..1; secure and encryption < manifest MinimumSecureEncryption (default 2) → warning + secure=false; StartSteamServer → `PlatformService.Initialize(RustPlatformHooks)` + UpdateServerInformation every 30 s + item defs every 3600 s (:826-832); then `Net.sv.Start`, `EACServer.DoStartup`.
- ServerParameters (RustPlatformHooks.cs:16-35): ("rust","Rust","2635", sv.secure, HasSwitch("-sdrnet"), server.ip, sv.port, query port per :48-55: `server.queryport` if set and ≠ game port, else max(server.port, rcon.port)+1). Null until NetworkPortsConfigured.
- SteamPlatform.StartSteamServer (platform/steam/.../SteamPlatform.cs:71-118): `new SteamServerInit(short, full)`, IpAddress, GamePort, Secure, VersionString, QueryPort (or WithQueryShareGamePort if 0) → `SteamServer.Init(252490, init, asyncCallbacks:false)` (on throw → warn + Abort/quit) → connect/disconnect log handlers → DedicatedServer=true → HideIP → `RequestFakeIP()` → **`LogOnAnonymous()`** → ValidateAuthTicketResponse hook. Callbacks pumped by `Update()` → RunCallbacks (:216-222).
- SteamServer.Init (platform/SteamServer.cs:276-318): sets env SteamAppId/SteamGameId; GameServer_Init(ip, gamePort, queryPort, mode 3 if Secure else 2, versionString, interface versions string); then AdvertiseServer=true, MaxPlayers=32, Product="252490", ModDir, GameDescription, Passworded=false.
- Advertising (ServerMgr.cs:1802-1890): ServerName=hostname, MaxPlayers, Passworded=false, MapName, GameTags (`mp,cp,pt,qp,$r,v2635,…,ts`), keys description_00.., hash, status, world.seed/size, pve, headerimage, logoimage, url, map_image_url, level_url, favendpoint, nexus.*, gmn/gmt, uptime, gc_*, fps, ent_cnt, build.
- No GSLT/token convar exists; search for gslt|steamtoken|LogOn( found nothing.

## 3. ServerUsers (ServerUsers.cs)
- Groups None, Owner, Moderator, Banned, SkipQueue (:13-20). User {steamid, group (string enum), username, notes, expiry long (≤0 = permanent; epoch secs)} (:23-48). `Get` lazily deletes expired entries (:73-85). One group per id (Set replaces) (:59-71).
- Folder: `server/<server.identity>/cfg` (identity default "my_server_identity"; Server.cs:42,1019,1325-1334).
- Load (:110-132): Clear; run `bans.cfg` then `users.cfg` as quiet server console scripts. Called at boot after `server.readcfg` (Bootstrap.cs:184-187).
- Save (:134-192) drops expired entries and writes CRLF lines:
  - bans.cfg: `banid <id> "<username>" "<notes>" <expiry>` (skips notes=="EAC")
  - users.cfg: `ownerid <id> "<u>" "<n>"`, then `moderatorid …`, then `skipqueueid …`
  - Values pass through SanitizeConfigValue + QuoteSafe.
- Reload of expiry: `GetTimestamp` treats 1..315360000 as relative (×unit) and anything else as absolute, so epoch expiries and -1 round-trip (Facepunch.Console/ConsoleSystem.cs:398-442).
- Auth level: Moderator=1, Owner=2, DeveloperList=3 (ConnectionAuth.cs:87-101). DeveloperList = `Application.Manifest.Administrators[].UserId` (DeveloperList.cs:7-18); developers also bypass protocol/branch checks and the queue.
- On spawn: `IsAdmin` flag = authLevel≠0, `IsDeveloper` flag from DeveloperList (BasePlayer.cs:11484-11485).
- Other checks: queue skip for dev/mod/owner/SkipQueue/reserved slot (ConnectionQueue.cs:196-224); chat name colour #5af default / #af5 owner or mod / #fa5 dev (ConVar/Chat.cs:222-237); Banned users can't chat (Chat.cs:253); companion app rejects Banned (CompanionServer.Handlers/BasePlayerHandler.cs:37).

## 4. Console commands (ConVar/Admin.cs unless noted; all `[ServerVar]`)
Duration arg = `GetTimestamp`: number + optional suffix s/m/h/d/w/M/Y, default unit hours; past → "Expiry time is in the past" (Admin.cs:1228-1240). Suffix text = " for <FormatSecondsLong>". Steam-id commands reply "This doesn't appear to be a 64bit steamid: X" if id < 7e16.

| cmd | args | behaviour / strings | saves? |
|---|---|---|---|
| kick :993 | player, reason | reply "Kicked: <name>"; chat "Kicking <name> (<reason or 'no reason given'>)" as SERVER #eee; kick "Kicked: <reason or 'No Reason Given'>", reserveSlot=false | – |
| skick :1008 | same | chat recorded only, "(SILENT) Kicking …" | – |
| kickall :1030 | reason | kicks every active player "Kicked: <reason>" (reserveSlot default true) | – |
| ban :1040 | player, reason="No Reason Given", [dur] | already banned → "User X is already banned"; Set Banned(displayName, reason, expiry); family-share owner also banned permanently; reply "Kickbanned User<sfx>: id - name[ and also banned ownerid N]"; chat "Kickbanning <name><sfx> (<reason>)"; Kick "Banned<sfx>: <reason>" | yes |
| banid :1189 | id, name="unnamed", reason="no reason", [dur] | if connected: name=displayName, owner banned (same expiry), chat + kick as above; reply `Banned User<sfx>: id - "name" for "reason"` | **no** |
| unban :1243 | id | "User X isn't banned" / "Unbanned User: X" | **no** |
| moderatorid :1072 / ownerid :1101 | id, name="unnamed", notes="no reason" | ownerid refuses callers with authLevel<2 ("Moderators cannot run ownerid"); already in group → "…already a Moderator/Owner"; online player gets IsAdmin + authLevel 1/2; "Added moderator/owner name, steamid X" | yes |
| removemoderator :1135 / removeowner :1162 | id | "isn't a moderator/an owner"; clears IsAdmin and authLevel=0; "Removed Moderator/Owner: X" | yes |
| skipqueueid :1276 / removeskipqueue :1302 / skipqueue :1262 | id[,name,notes] | SkipQueue group; skipqueue = promote a currently queued player | no |
| banlist :1488 / listid :1500 | – | "N id : X.XXX min\|permanent"; listid adds header "ID filter list: empty\|1 entry\|N entries" (ServerUsers.cs:194-234) | – |
| banlistex :1494 | – | `N id "user" "notes" expiry` (ServerUsers.cs:236-256) | – |
| mute :1506 / unmute :1531 / mutelist :1546 | player(or sleeper), [dur] | see §7 | – |
| server.writecfg (ConVar/Server.cs:1337) | – | write serverauto.cfg (Saved ServerAdmin vars) + ServerUsers.Save; "Config Saved" | yes |
| also | users, sleepingusers, players, status :180, say :1362 | – | – |

Teleport etc. (ConVar/Global.cs:632-1168): teleport, teleport2me, teleporteveryone2me, teleportsleepers2me, teleportnonsleepers2me, teleportteam2me, teleporttargetteam2me, teleportany, teleport2nearest, teleport2entityid, teleportpos, teleportlos, teleport2owneditem, teleport2autheditem, teleport2marker, teleport2grid, teleport2death, teleport2satellitecrashsite, teleport2mission, teleportboat2marker, teleportboatpos, teleportboat2grid; kill :299.

## 5. Kick wire / DisconnectReason
- `Server.Kick(cn, msg, logfile=false)` (Facepunch.Network/Network/Server.cs:111). Raknet impl (Facepunch.Raknet/.../Server.cs:82-115): write packet `DisconnectReason`(=14, Message.cs:23) + String(msg), SendImmediate ReliableUnordered/Immediate; console log "<cn> kicked: msg"; peer.Kick; `OnDisconnected("Kicked: "+msg)`. SteamNetworking transport is the same (SteamNetworking.cs:367-395).
- `BasePlayer.Kick(reason, reserveSlot=true)` sets canReserveSlot, then sv.Kick (BasePlayer.cs:13100-13107).
- Client→server DisconnectReason: string ≤4096 is logged "disconnecting: …", then Disconnect (ServerMgr.cs:217-237, 350-356).

## 6. RCON / permission model
- HasPermission (Facepunch.Console/ConsoleSystem.cs:118-173): ServerVar ⇒ ServerAdmin=true (ServerVar.cs:6). Allowed if IsUnrestricted, IsRcon, or IsConnectionAdmin (connected and authLevel≠0 and trusted). RconOnly vars refuse connections/command blocks. ServerUserVar ⇒ any connection.
- `Option.Server` sets FromRcon=true (ConsoleSystem.cs:892-902), so the server console (ServerConsole.cs:234) and cfg files run at full rights. Client F1 commands → ConsoleNetwork.OnClientCommand → `Option.Server.FromConnection(conn)` (ConsoleNetwork.cs:19-46).
- RCON (Facepunch/RCon.cs): `rcon.port` (0 ⇒ server.port), `rcon.ip`, `rcon.web`=true (websocket), `rcon.print`, MaxConnections 500 / PerIP 5 (:349-365). **Password only from the command line** `-rcon.password`/`+rcon.password`; empty or weak list (changeme, password, 123456 …) ⇒ RCON disabled; <8 chars ⇒ warning (:529-547). Bans file `cfg/rcon-bans.cfg`; optional SSL `-rcon.ssl`/`-rcon.sslpwd` (:552-561). Commands run via `Option.Server.Quiet().FromRconConnection` (:672). Also rcon.ban_ip/unban_ip/print_rcon_* (:397-502).

## 7. Mute & misc moderation
- `mute <player> [dur]`: State.chatMuteExpiryTimestamp = expiry or 0; messages "You have been muted for X" / "You have been permanently muted"; chatMuted=true; flag `PlayerFlags.ChatMute` (Admin.cs:1506-1528). `unmute` clears these and sends "You have been unmuted" (:1531-1543). `mutelist` = players with ChatMute (:1546-1556).
- Expiry sweep every 60 s per muted player; sends "You have been unmuted" (BasePlayer.cs:10968-10977). Flag restored from persisted PlayerState on load (:11182-11185). Centralized bans can set mute (§1).
- `Chat.sayAs` drops ChatMute and Banned senders, strips control chars, caps at 128 chars, rejects leading "/" or "\" (Chat.cs:239-273).
- No `mutevoice`/`mutechat` convars exist (grep). There is no in-play ServerUsers.Is(Banned) poll; bans act at connect time (ConnectionAuth, Auth_Steam owner check) and by explicit kick from ban/banid.
