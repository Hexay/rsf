# 08 — Connection lifecycle and wire protocol (build 25675327)

This spec is for a Rust implementer writing a server or a headless client that talks to the real game.
Everything below comes from decompiling the dedicated server's managed DLLs with ilspycmd 9.0.0.7889.
Citations point at `out/decomp/...` (gitignored, so regenerate with ilspycmd; never commit it):

- `net/` is Facepunch.Network.dll, `raknet/` is Facepunch.Raknet.dll, `steamnet/` is Facepunch.SteamNetworking.dll
- `acs/` holds Assembly-CSharp types, `data/` holds Rust.Data types, `global/` holds Rust.Global, `platform/` holds Rust.Platform*
- **[read]** means taken directly from the code. **[inferred]** means a deduction that has not been checked against a live capture.

The dedicated server binary contains the server half of the code and the transport client. It does
**not** contain the game's client-side handlers (for example `NetworkCryptographyClient` or what
the client does on `Approved`). Client behaviour is therefore described only by what the server
expects from it.

---

## 0. Version constants (Q6)

| Constant | Value | Source |
|---|---|---|
| `Rust.Protocol.network` | **2634** | `global/Rust.Protocol.cs:5` [read] |
| `Rust.Protocol.save` | **289** | `global/Rust.Protocol.cs:7` [read] |
| `Rust.Protocol.report` / `persistance` / `analytics_db` / `ping` | 1 / 18 / 1 / 1 | `global/Rust.Protocol.cs:9-15` |
| printable | `"2634.289.1"` | `global/Rust.Protocol.cs:17` |

**Correction:** "protocol 289" is the *save/worldgen* protocol. The **network protocol the client
must send is 2634.** It is checked in three places:

1. `acs/ServerMgr.cs:566-575`: protocol `> 2634` kicks with "Wrong Connection Protocol: Server update required!" and `< 2634` kicks with "...Client update required!". Both are hard kicks.
2. `acs/ConnectionAuth.cs:70-78`: protocol `!= 2634` rejects with "Incompatible Version" unless the userid is in `DeveloperList`.
3. `acs/NetworkCryptographyServer.cs:14,26`: 2634 is also the seed of the level-1 XOR cipher (§4).

Other version gates:
- **Branch.** `acs/ServerMgr.cs:555-565` kicks when `server.branch` is non-empty and differs from the client's branch string. The default is `""` (`acs/ConVar.Server.cs:147`).
- **Changeset and build time.** `acs/ConnectionAuth.cs:122-130` applies this only when `authLevel == 0` *and* the Facepunch-fetched manifest has `Metadata.ClientVersions[<branch>]`. In that case the client's `clientChangeset` and `clientBuildTime` must be at least the manifest values, or it is rejected. [inferred] An offline server has no manifest, so this check is skipped.
- `BasePlayer.EnterGame` stamps `State.protocol = 289` on player state (`acs/BasePlayer.cs:11309`).

---

## 1. Message types and packet ids (Q1)

`Network.Message.Type : byte` (`net/Network/Message.cs:7-40`) [read]:

| Type | Val | Wire id | Type | Val | Wire id |
|---|---|---|---|---|---|
| First | 0 | 140 | Tick | 15 | 155 |
| Welcome | 1 | 141 | Message | 16 | 156 |
| Auth | 2 | 142 | RequestUserInformation | 17 | 157 |
| Approved | 3 | 143 | GiveUserInformation | 18 | 158 |
| Ready | 4 | 144 | GroupEnter | 19 | 159 |
| Entities | 5 | 145 | GroupLeave | 20 | 160 |
| EntityDestroy | 6 | 146 | VoiceData | 21 | 161 |
| GroupChange | 7 | 147 | EAC | 22 | 162 |
| GroupDestroy | 8 | 148 | EntityFlags | 23 | 163 |
| RPCMessage | 9 | 149 | World | 24 | 164 |
| EntityPosition | 10 | 150 | ConsoleReplicatedVars | 25 | 165 |
| ConsoleMessage | 11 | 151 | QueueUpdate | 26 | 166 |
| ConsoleCommand | 12 | 152 | SyncVar | 27 | 167 |
| Effect | 13 | 153 | PackedSyncVar | 28 (=Last) | 168 |
| DisconnectReason | 14 | 154 | Count | 29 | — |

**The offset of 140 is confirmed.** It is `Network.Defines.lowestUserPacket = 140` with `packetHeaderSize = 1`
(`net/Network/Defines.cs:5-7`). The writer adds it in `NetWrite.PacketID(t)`: `UInt8((byte)t + 140)`
(`net/Network/NetWrite.cs:186-191`). The reader subtracts it in `Raknet.Server.ProcessRead`: `b -= 140`
(`raknet/.../Server.cs:200-219`).

Bytes below 140 are RakNet's own message ids, and the managed layer consumes them
(`raknet/.../Server.cs:117-152`, `raknet/.../PacketType.cs`):

| Id | RakNet message | What the server does |
|---|---|---|
| 19 | NEW_INCOMING_CONNECTION | `OnNewConnection` |
| 21 | DISCONNECTION_NOTIFICATION | disconnect |
| 22 | CONNECTION_LOST | "Timed Out" |
| 16 / 17 / 20 / 23 | client side only | handled by the client (`raknet/.../Client.cs:49-83`) |

Every other id below 140 is swallowed. A user packet from a GUID that has no `Connection` is dropped
(`Server.cs:208`).

`Message.EncryptionPerType[30]` (`net/Network/Message.cs:42-47`) says which types are encrypted
when encryption is on. Index = type. **Not encrypted:**

- First 0, Welcome 1, Auth 2, Approved 3, Ready 4
- RequestUserInformation 17, GiveUserInformation 18
- EAC 22, World 24, ConsoleReplicatedVars 25, QueueUpdate 26

`BaseNetwork.Encrypt`/`Decrypt` also skip type 0 and any type `>= 28`
(`net/Network/BaseNetwork.cs:536-537, 581-593`). So **PackedSyncVar (28) is never encrypted**,
even though its table entry is `true`.

---

## 2. Transport and framing (Q2)

### 2.1 How the transport is chosen

`Bootstrap` picks the transport from command-line switches (`acs/Bootstrap.cs:120-135, 215-223`) [read]:

| Switch | Transport |
|---|---|
| `-swnet` | `SteamNetworking.Server(sdr:false)` |
| `-sdrnet` | `SteamNetworking.Server(sdr:true)` |
| `-raknet` or **no switch (the default)** | `Facepunch.Network.Raknet.Server` |

- `server.netprotocol` is a read-only command that returns `Net.sv.ProtocolId`: `"rak"` or `"sw"` (`acs/ConVar.Server.cs:1383-1390`, `raknet/.../Server.cs:12`, `steamnet/.../SteamNetworking.cs:266`). It cannot be used to *select* the transport.
- `-nonetworkthread` turns off the read, decrypt and write worker threads (`acs/Bootstrap.cs:115-118`).
- The server is created with `Peer.CreateServer(ip, port, 1024)`, so at most 1024 connections (`raknet/.../Server.cs:27`).
- The client is created with `Peer.CreateConnection(host, port, retries 12, retryDelay 400 ms, timeout 0)` (`raknet/.../Client.cs:25`).
- The RakNet offline handshake (OpenConnectionRequest 1/2, MTU, the RakNet protocol-version byte) runs inside the native `RakNet.dll` and is **not visible in managed code**. [inferred] Facepunch's fork may change the version byte and MTU, so get these from a packet capture (see research/07).

### 2.2 Packet layout (identical on both transports)

Each RakNet user message is exactly one game packet:

```
byte0      = Message.Type + 140
byte1..N   = payload (little-endian; no length field for the packet as a whole)
```

- **Integers and floats** are raw little-endian `unmanaged` writes, with no varints (`net/Network/NetWrite.cs:193-246`, `NetRead.cs:320-368`).
  - `Bool` is one byte.
  - `Vector3` is 3×f32, and `Quaternion` and `Color` are 4×f32.
  - `EntityID`, `ItemID` and `ItemContainerID` are u64. `GroupID` is u32.
- **Strings.** `String(s)` is a **u32 LE byte length** followed by UTF-8 (`NetWrite.cs:271-291, 376-400`).
  - An empty or null string is written as a u32 of 0.
  - A varint length is used only when `variableLength=true`. No handshake message does this.
  - On read, `String(max)` truncates to `max` *chars* and replaces control characters with spaces (`NetRead.cs:161-182`).
  - `StringRaw(max)` returns `""` when the length is greater than `max`, **without consuming the bytes**, which desyncs the stream. Clients must respect the maximums (`NetRead.cs:184-193`).
- **Byte blobs.** `BytesWithSize` is a u32 length followed by the bytes. The default maximum is 10 MiB (`NetRead.cs:254-271`).
- **Protobuf payloads.** `Proto(p)` writes the message **with no length prefix**. The decoder stops at end-of-stream or at a 0 tag byte (`data/ProtoBuf.Approval.cs:217-226`). So a proto must be the last item in a packet.
- **Proto field order is enforced.** `BufferStream.ValidateFieldOrder` throws if a field id is lower than the previous one, or repeats when the field is not repeated (`data/BufferStream.cs:394-404`).
  - Writers must emit fields in ascending field-number order.
  - Inbound RPC, Tick and Ready messages also get a 4096 field-operation budget (`net/Network/NetRead.cs:451-454`).
- Inbound packet limits:
  - A packet must be at most 4 MiB (`raknet/.../Server.cs:158`) and a whole number of bytes, at least 8 bits (`:172`).
  - A connection is kicked with "Packet Flooding" at 1500 packets/s (`net/Network/Server.cs:11`, `raknet/.../Server.cs:165`).
  - Each IP may hold at most 5 connections (`net/Network/Server.cs:13, 223-235`).

**Mapping `SendInfo` to RakNet** (`raknet/.../Peer.cs:275-294`, `net/Network/SendInfo.cs`):

| SendMethod | RakNet reliability | Priority | RakNet priority |
|---|---|---|---|
| Reliable (default) | 3 RELIABLE_ORDERED | Normal (default) | 2 MEDIUM |
| ReliableUnordered | 2 RELIABLE | Immediate | 0 IMMEDIATE |
| Unreliable | 0 UNRELIABLE | | |

The channel is the RakNet ordering channel, and its default is 0.

`ProcessWrite` sends bytes `[0 .. Offset+Count)` of the (possibly encrypted) buffer. Byte 0, the
packet id, is never encrypted (`raknet/.../Server.cs:306-315`, `BaseNetwork.cs:559-595`).

`RustRelay` (`net/Network.Relay/*`) can mirror writes when `RustRelay.Config.Enabled`. It is off by
default and can be ignored [inferred].

---

## 3. Server-side connection lifecycle (Q3)

The connection states are `Unconnected(0) → Connecting → InQueue → Welcoming → Connected → Disconnected`
(`net/Network/Connection.cs:12-20`). Every flood check below kicks when the per-type rate is at
least the limit, measured over roughly 1 s.

### Step 1. RakNet connects, and the server asks for user info

On `NEW_INCOMING_CONNECTION` the server creates a `Connection{guid, ipaddress, active=true}` and
applies the per-IP limit. It then immediately sends:

- **S→C `RequestUserInformation` (157)**, Reliable. Payload: **empty**, just the id byte (`net/Network/Server.cs:206-240`).

### Step 2. C→S `GiveUserInformation` (158)

The handler is `ServerMgr.OnGiveUserInformation` (`acs/ServerMgr.cs:522-591`). The state must be
Unconnected, otherwise "Invalid connection state". More than one of these per second is a kick
(`:123`). The fields are read **in this exact order**:

| # | Type | Field | Check |
|---|---|---|---|
| 1 | u8 | magic | must be **228** ("Invalid Connection Protocol") |
| 2 | u64 | userid (SteamID64) | must be non-zero (`ConnectionAuth.cs:65`) |
| 3 | u32 | protocol | must be **2634** |
| 4 | str (max 128) | os | must be non-empty, otherwise an exception and a kick. Values are `windows`, `linux`, `mac`, or `editor` (`EACServer.cs:394`) |
| 5 | str (max 256) | username | after trimming CR/LF/TAB it must be non-empty |
| 6 | str (max 128) | branch | read only if at least 4 bytes remain, which is always true in practice. Send `""` |
| 7 | u32 + bytes | auth token (Steam session ticket) | 1..512 bytes on read. `ConnectionAuth` needs **at least 32** |
| 8 | u32 + utf8 (max 128) | anticheatId (EOS ProductUserId) | read with `StringRaw`. May be empty |
| 9 | u32 + utf8 (max 2048) | anticheatToken (EOS JWT) | read with `StringRaw`. May be empty |
| 10 | i32 | clientChangeset | |
| 11 | i64 | clientBuildTime | |
| 12 | str (max 256) | language | |

The state then moves to Connecting, and `ConnectionAuth.OnNewConnection` runs.

### Step 3. `ConnectionAuth` (`acs/ConnectionAuth.cs:57-132`)

The synchronous checks come first:

- The token, the userid and the protocol (above).
- A ban check against `ServerUsers`.
- The auth level is set to 1 for a Moderator, 2 for an Owner, or 3 for anyone in `DeveloperList`.

Then a coroutine runs these in sequence: **Auth_Steam → Auth_EAC → Auth_CentralizedBans → Auth_Nexus → Auth_PremiumServer**.

After the coroutine:

- The userid must not already be playing, joining or queued ("You are already connected as a player!").
- The changeset gate from §0 applies.
- Finally `Approve` calls `ConnectionQueue.Join`.

**Auth_Steam** (`acs/Auth_Steam.cs:13-65`), which runs **regardless of encryption or secure mode**:

- The server calls `PlatformService.Instance.BeginPlayerSession(userid, token)`, which is `SteamServer.BeginAuthSession` (`platform/steam/.../SteamPlatform.cs:135-138`, `platform/SteamServer.cs:395-405`).
  - If that does not return `OK`, the player is rejected **immediately** with "Steam Auth Failed".
  - [inferred] Steam's `BeginAuthSession` checks the ticket signature and the steamid locally, so a fabricated ticket fails here.
- The server then waits up to 30 s for `OnValidateAuthTicketResponse` (`acs/ServerMgr.cs:827-829`):
  - **OK** is accepted.
  - **VACBanned** and **PublisherBanned** are rejected.
  - **TimedOut** becomes "ok" when `server.strictauth_steam` is false (the default, `acs/ConVar.Server.cs:87`), for `authLevel 0` and a non-editor os (`Auth_Steam.cs:91-97`).
  - Any other response (NoLicense, LoggedInElsewhere, and so on) is rejected.
  - No response within 30 s is rejected with "Steam Auth Timeout".
- `-nosteam` skips `SteamServer.Init` (`acs/Bootstrap.cs:599-601`, `platform/base/PlatformService.cs:10`). [inferred] `BeginAuthSession` then hits a null `Internal` and throws inside the coroutine, so the connection hangs and is never approved. That is not a usable bypass.
- **Conclusion.** A vanilla server with no mods **always needs a real Steam session ticket** for the claimed SteamID, from an account that owns Rust (app 252490). There is no ConVar that skips it.
  - A headless client must get one through Steamworks (`ISteamUser::GetAuthSessionTicket`) on a logged-in Steam client.
  - Our own server can skip the check, and so can a Harmony patch on `Auth_Steam.Run`.

**`server.secure` does not exist in this build.** No `secure` ServerVar exists in `acs/ConVar.Server.cs`. `Net.sv.secure`
starts as `true` (`net/Network/Server.cs:47`) and is cleared only in `ServerMgr.OpenConnection`
(`acs/ServerMgr.cs:660-676`):

- by the `-insecure` switch, which also clamps encryption to 0..1, or
- automatically when `server.encryption` is below `Manifest.Features.MinimumSecureEncryption`, which defaults to 2.

So **`+server.encryption 0` (or 1) on its own makes the server insecure.** In the same way,
**`server.eac` does not exist**. The only EAC-related ServerVars are `eac_gameplay_data`, `anticheattoken`
and `strictauth_eac` (`ConVar.Server.cs:77-84`). An unknown `+server.secure` or `+server.eac` is
ignored [inferred, which is ConsoleSystem's usual behaviour].

**Auth_EAC** (`acs/Auth_EAC.cs:11-48`, `acs/EACServer.cs:375-417`):

- When `Net.sv.secure == false`, `OnJoinGame` marks status Invalid and then calls `OnAuthenticatedLocal` and `OnAuthenticatedRemote`. As a result `authStatusEAC = "ok"` and the connection's EAC status becomes `RemoteAuthComplete`, so `EACServer.IsAuthenticated` returns true (`EACServer.cs:120-142, 411-416`).
- The EOS SDK is never initialised (`DoStartup`, `EACServer.cs:274-315`), and **no `EAC` (162) packets are exchanged**. The anticheat id and token are ignored.
- `usePerPlayerRequiredSystemConfig` makes an HTTP request to the Facepunch API before this. Leave it at its default.

**Auth_CentralizedBans** passes when `server.bansServerEndpoint` is empty (`acs/Auth_CentralizedBans.cs:34-38`).
**Auth_Nexus** passes when Nexus has not been started (`acs/Auth_Nexus.cs:18-22`).
**Auth_PremiumServer** passes when `server.premium` is false (`acs/Auth_PremiumServer.cs:16-20`).

`Connection.isAuthenticated` requires all five statuses to be "ok" (`net/Network/Connection.cs:229-239`).

### Step 4. The queue (`acs/ConnectionQueue.cs`)

`Join` (`:57-67`) goes straight to `JoinGame` when the queue is empty and the server is not full,
or when the player can skip the queue. Players who can skip are dev, moderator, owner, `SkipQueue`
group members, and holders of a reserved rejoin slot. Everyone else gets state InQueue.

While queued:

- **S→C `QueueUpdate` (166)** is sent every 10 s: `u16 queued_count, u16 position` (`:98-105`).
- `Cycle` dequeues the head of the queue when a slot is free (`:69-84`).
- `JoinGame` sets state Welcoming and calls `ServerMgr.JoinGame` (`:124-132`).

### Step 5. S→C `Approved` (143), sent by `ServerMgr.JoinGame` (`acs/ServerMgr.cs:2027-2062`)

The payload is a `ProtoBuf.Approval` with no length prefix (`data/ProtoBuf.Approval.cs:851-952`).
Fields are listed in field-number order:

| # | Field | Proto type | Value the server sets |
|---|---|---|---|
| 2 | level | string, **required** | `Application.loadedLevelName` |
| 3 | hostname | string | `server.hostname` |
| 4 | modded | bool | (unset) |
| 5 | official | bool | `server.official` |
| 6 | steamid | u64 | (unset) |
| 7 | ipaddress | u32 | (unset) |
| 8 | port | int32 (varint) | (unset) |
| 9 | levelSeed | u32 | `World.Seed` |
| 10 | levelSize | u32 | `World.Size` |
| 11 | checksum | string | `World.Checksum` |
| 12 | encryption | u32 | effective level, see below |
| 13 | levelUrl | string | `server.levelurl` (`World.Url`, `acs/Bootstrap.cs:370`) |
| 14 | levelTransfer | bool | `server.leveltransfer`, **default true** (`ConVar.Server.cs:54`) |
| 15 | version | string | `"<scm branch>#<changeId>"` |
| 16 | levelConfig | string | `World.Config.JsonString` |
| 17 | nexus | bool | `World.Nexus` |
| 18 | nexusEndpoint | string | |
| 19 | nexusId | int32 | |
| 20 | dnsEndpoint | string | `server.favoritesEndpoint` |

The effective encryption level is `server.encryption`, capped at 1 when the server is not secure
or when the client is an editor on the dev list (`ServerMgr.cs:2031-2039`).

`Approved` is sent in plaintext (type 3 is not in the encryption table), and only *after* it is
written does the server set `connection.encryptionLevel = level` and `connection.connected = true`
(`:2059-2061`). From that point the levels in §4 apply in both directions.

### Step 6. The client loads the world

The `Approval` message gives the client the level name, seed, size and checksum, plus the `levelUrl`
of a custom map (an HTTP download the client handles itself).

[inferred] For a procedural map the client generates terrain, splat and topology locally from seed and
size. Because worldgen is deterministic, the bit-exact port in research/02 and research/03 can
reproduce it. The checksum lets the client confirm it built the same world, but the code that
compares it is client-side and not visible here.

When `levelTransfer` is true the client may ask the server for the world's prefab and path lists:

- **C→S `World` (164)**: an `i32` equal to 1 (Request). Only one per second is allowed (`maxpacketspersecond_world=1`), the connection must already be `connected` and `World.Transfer` must be true (`acs/ServerMgr.cs:284-310`, `acs/WorldNetworking.cs:13-19`).
- **S→C `World` (164)**: a series of `ProtoBuf.WorldMessage` messages (`WorldNetworking.cs:21-82`). Each carries `status` (field 1, enum: Request=1, Receive=2, Done=3), `prefabs` (field 2, repeated PrefabData, 100 per packet) and `paths` (field 3, repeated PathData, 10 per packet). The last one has status Done. A second request is ignored.
- Heightmap, splat and other terrain maps are **not** transferred. [inferred] The client generates them from seed and size, or reads them from the downloaded `.map`.

### Step 7. C→S `Ready` (144), handled by `ServerMgr.ClientReady` (`acs/ServerMgr.cs:142-168, 420-464`)

The client must be `connected` and in state **Welcoming**, otherwise the server kicks with "Invalid connection state". The limit is one per second.

The payload is a `ProtoBuf.ClientReady` (`data/ProtoBuf.ClientReady.cs:332-339, 516-526`):

| # | Field | Notes |
|---|---|---|
| 1 | clientInfo | repeated `{1 name: string, 2 value: string}`, at most 512 elements; these become `connection.info` key/value pairs |
| 2 | globalNetworking | bool |
| 3 | party | PartyData, optional |

The server then does the following:

1. Sets state Connected and calls `connectionQueue.JoinedGame`.
2. Calls `SpawnPlayerSleeping(userid)`, which reuses the user's sleeper if one exists, and otherwise `SpawnNewPlayer` (`ServerMgr.cs:360-418`).
   - `SpawnNewPlayer` creates `assets/prefabs/player/player.prefab` at `FindSpawnPoint`.
   - The player starts dead with health 0 and is spawned with `limitNetworking`.
   - It then gets `PlayerInit(connection)`.
   - If the player has no respawn options and no previous life, the server calls `Respawn()`. A game mode may take over this step instead.
3. Calls `SendRespawnOptions` and `LoadClanInfo`, then sends a sign-in notification.
4. **S→C `ConsoleReplicatedVars` (165)**: `i32 count`, then `count × (str name, str value)` (`ServerMgr.cs:2164-2176`).

### Step 8. `BasePlayer.PlayerInit` and the initial snapshot (`acs/BasePlayer.cs:11424-11500`)

PlayerInit does the following:

- Sets the Connected flag, adds the player to the active list, and copies userid and displayName from the connection.
- Sets **PlayerFlags.ReceivingSnapshot** (value 8, `:168, :11451`).
- Sets IsAdmin when authLevel is not 0.
- If the player is dead, switches it to the Limbo group and sends `GroupChange`.
- Calls `net.OnConnected(c)` and `net.StartSubscriber()`.
- **S→C `Entities` (145)**: the player's own entity (`SendAsSnapshot`, `acs/BaseNetworkable.cs:711-725`).
- `GlobalNetworkHandler.StartSendingSnapshot` sends global-entity snapshots. It is gated by `net.limit_global_update_broadcast` and `ClientReady.globalNetworking` (`acs/GlobalNetworkHandler.cs:120-128`).
- **S→C `RPCMessage` "StartLoading"** to the player.
- Starts EAC loading, which does nothing when the server is insecure.

Then the server ticks:

- `UpdateSubscriptions` (`BasePlayer.cs:11242-11289`) subscribes the player to the network groups around it, without limit while it is ReceivingSnapshot.
- For each group the player enters (`BasePlayer.cs:12063-12073`):
  - **S→C `GroupEnter` (159)**: `u32 groupId` (`acs/ServerMgr.cs:1908-1917`).
  - Every networkable in that group is added to `SnapshotQueue`. These go out as `Entities` packets, at most `server.updatebatchspawn=1024` per tick while spawning (`BasePlayer.cs:5502-5567`).
- Once `SnapshotQueue` is empty **and** `EACServer.IsAuthenticated` is true (always the case when insecure), `EnterGame()` runs (`BasePlayer.cs:11091-11096, 11291-11361`). It:
  - clears ReceivingSnapshot,
  - sends **RPC "FinishLoading"**,
  - then sends mission, hostile, fog, pet and other RPCs,
  - and sends **RPC "ForceViewAnglesTo"(Vector3 forward)**.
- After `EnterGame`, an alive player that sends no `Tick` for `server.playertimeout = 60` s is kicked as "Unresponsive" (`BasePlayer.cs:11012-11015`, `ConVar.Server.cs:376`).

### Other control messages

- **S→C `DisconnectReason` (154)**: `str reason`, ReliableUnordered and Immediate. It is followed by the RakNet close (`raknet/.../Server.cs:82-115`).
- **C→S `DisconnectReason`**: `str reason` (max 4096), then the server disconnects (`ServerMgr.cs:217-241, 350-358`).
- Any C→S type that `ServerMgr.OnNetworkMessage` does not handle is **kicked** with "Sent Unhandled Message" (`:335-348`). The handled types are GiveUserInformation, Ready, RPCMessage, ConsoleCommand, DisconnectReason, Tick, EAC, World and VoiceData.

---

## 4. Encryption (Q4)

The levels are set by `server.encryption`, which defaults to 2 (`acs/ConVar.Server.cs:68-69`). The
level that applies to a client is the one sent in `Approval.encryption`. The server installs
`NetworkCryptographyServer` (`acs/ServerMgr.cs:692`).

**Level 0: plaintext.** `Encrypt` returns the buffer untouched when `encryptionLevel == 0`
(`net/Network/BaseNetwork.cs:573-576`). `Decrypt` does nothing except set `trusted = isAuthenticated` (`:526-529`).

**Level 1: XOR obfuscation, not encryption.** `Craptography.XOR(2634, src, dst)` (`acs/Craptography.cs:35-44`,
called from `acs/NetworkCryptographyServer.cs:14,26`):

```
k = 2634 % 256 = 74
out[i] = in[i] ^ HASH[(74 + i) % 256]      // HASH = the 256-byte table at Craptography.cs:5-33
```

- It is applied to payload bytes 1..N (byte 0, the packet id, is left alone), in both directions, and only for types whose `EncryptionPerType` entry is true and whose type is in 1..27.
- The operation is symmetric, and the offset restarts at 0 for every packet.
- There is no key exchange.

**Level 2: EAC/EOS `ProtectMessage` / `UnprotectMessage`** (`acs/EACServer.cs:50-106`).

- The key is negotiated by EAC itself through the EAC (22) channel, which is outside these DLLs.
- [inferred] The trailer appended by `ProtectMessage` carries a "trusted" bit, which the server reads at `buf[len-17] & 1` once the packet is at least 23 bytes (`BaseNetwork.cs:542-548`). That suggests a 16-byte MAC.
- Level 2 needs a secure server, because it is capped to 1 when the server is insecure.

**libsodium is not used** anywhere on this path. The level-2 cryptography is entirely inside the native EOS anti-cheat SDK.

**For our target**, `+server.encryption 0` makes the server insecure and turns EAC off. `Approval.encryption = 0`, and **every packet is plaintext**.
With encryption 1 you must apply the XOR above to the encrypted types once you have received `Approved`.

---

## 5. Steady state (Q5)

### C→S `Tick` (155): delta-encoded `PlayerTick` (`acs/BasePlayer.cs:15181-15207`)

- The rate limit is `server.maxpacketspersecond_tick = 300`.
- The server decodes with `read.ProtoDelta(lastReceivedTick)`. The baseline starts as `new PlayerTick()` (`BasePlayer.cs:1364`) and becomes a copy of each decoded tick.
- Fields of the `PlayerTick` message (`data/PlayerTick.cs:205-245, 499-572`):

| # | Field | Type | Delta rule (the client's writer) |
|---|---|---|---|
| 1 | inputState | InputMessage, **required** | always sent; inner fields are delta-encoded |
| 2 | position | Vector3 | sent only if changed |
| 4 | modelState | ModelState, **required** | always sent; written with a 2-byte length (padded varint `0x80\|n, 0x00` when shorter) |
| 5 | activeItem | u64 ItemId | always sent |
| 6 | eyePos | Vector3 | sent only if changed |
| 7 | parentID | u64 NetworkableId | always sent |
| 8 | deltaMs | u32 | sent only if changed |

- **Vector3** (`data/UnityEngine.Vector3Serialized.cs`) is a nested message `{1 x, 2 y, 3 z}`, each a fixed32 float. The tags are 13, 21 and 29.
- **InputMessage** (`data/InputMessage.cs:14-20, 149-159`):

| # | Field | Type |
|---|---|---|
| 1 | buttons | varint int, a BUTTON bitmask |
| 2 | aimAngles | Vector3 |
| 3 | mouseDelta | Vector3 |

- **ModelState** (`data/ModelState.cs:520-620`) has fields 4 waterLevel (f32), 10 lookDir (V3), 11 flags (int), 12 poseType, 13 inheritedVelocity (V3), 14 ladderType, 15 guidePosition (V3), and 16..21 more.
- **Gotcha [inferred]:** the server's `lastReceivedTick` belongs to the `BasePlayer` and is never reset in `PlayerInit`, and a sleeper is reused when its owner reconnects. So the client should send `position`, `eyePos` and `deltaMs` explicitly in its first ticks, rather than relying on an empty baseline.
- [inferred] Movement is client-authoritative and checked by antihack (fly, speed and noclip checks in `ConVar.AntiHack`).

### C→S `RPCMessage` (149)

The payload is `u64 entityId, u32 rpcNameId`, followed by arguments that depend on the RPC
(`acs/ServerMgr.cs:480-498`). The name id is `StringPool.Get(name)`, a hash taken from the game
manifest's `pooledStrings` (`acs/StringPool.cs`). The default limit is 200/s. For example, the
keep-alive RPC is `ClientKeepConnectionAlive` (`BasePlayer.cs:11381-11386`).

### C→S `ConsoleCommand` (152)

The payload is a `StringRaw`: a u32 length followed by UTF-8, max 100000 (`acs/ConsoleNetwork.cs:19-46`). The reply is S→C `ConsoleMessage` (151) carrying `str`.

### Server-to-client messages

| Message | Payload | Source |
|---|---|---|
| `Entities` 145 | `u32 entityUpdates` (a per-connection counter, incremented for each ordered send; `0xFFFFFFFF` means unordered), then a `ProtoBuf.Entity` | `BaseNetworkable.cs:711-756`, `BasePlayer.cs:5553-5564` |
| `EntityDestroy` 146 | `u64 entityId, u8 DestroyMode`, sent to the group's subscribers | `BaseNetworkable.cs:654-666`; a per-connection version is at `acs/BaseEntity.cs:2415-2418` |
| `EntityPosition` 150 | `u64 id, V3 pos (3×f32), V3 eulerRot, f32 time, [u64 parentId only if the entity has a parent]`, ReliableUnordered and Immediate | `BaseNetworkable.cs:830-884` |
| `EntityFlags` 163 | `u64 id, i32 flags` | `acs/BaseEntity.cs:1754-1758` |
| `RPCMessage` 149 | `u64 entityId, u32 StringPool(funcName)`, then args | `acs/BaseEntity.cs:2715-2718`, `acs/NetworkWriteEx.cs:7-117` |
| `GroupChange` 147 | `u64 entityId, u32 newGroupId` | `BaseNetworkable.cs:694-709` |
| `GroupEnter` 159 | `u32 groupId`; the entities of the group then arrive as `Entities` | `ServerMgr.cs:1908-1917` |
| `GroupLeave` 160 | `u32 groupId`, immediately followed by `GroupDestroy` 148 `u32 groupId` | `ServerMgr.cs:1919-1932` |
| `ConsoleCommand` 152 | `str` (a built command line, for example `chat.add ...`) | `acs/ConsoleNetwork.cs:59-133` |
| `VoiceData` 161 | `u64 entityId, u32 len + bytes` | `BasePlayer.cs:15209-15225` |

`ProtoBuf.Entity` (`data/ProtoBuf.Entity.cs`, about 200 optional sub-messages) is written by
`BaseNetworkable.Save` and its overrides (`acs/BaseNetworkable.cs:886-902, 1505-1548`). Its main fields:

| # | Field | Notes |
|---|---|---|
| 1 | baseNetworkable | `{1 uid u64, 2 group u32, 3 prefabID u32}` |
| 2 | baseEntity | |
| 3 | basePlayer | |
| 4 | worldItem | |
| 10 | parent | |
| 100 | createdThisFrame | bool, tag bytes `A0 06` |

RPC argument encodings (`acs/NetworkWriteEx.cs:7-117`):

- Primitives are raw little-endian.
- A string is a u32 length followed by UTF-8.
- `byte[]` is written raw with no length (callers write the length first).
- `BaseEntity` becomes a u64 net id, and `BasePlayer` becomes a u64 userID (`u64::MAX` for null).
- An `IProto` is written raw, with no length, so it must be the last argument.

### The minimum a server must send for a real client to spawn and walk [inferred from the server flow above]

1. `RequestUserInformation`, then accept `GiveUserInformation`.
2. `Approved` with level, seed, size, checksum and `encryption=0`. If the client sends `World` requests, answer with WorldMessage, ending with Done.
3. On `Ready`:
   - `Entities` for the player entity, with baseNetworkable, baseEntity (position) and basePlayer (userid, name, flags with ReceivingSnapshot set, the model state, and so on).
   - RPC `StartLoading`.
   - `GroupEnter` for at least the player's group, with `Entities` for the nearby entities (terrain and monuments come from worldgen, not from the network).
   - RPC `FinishLoading`, plus the player snapshot with ReceivingSnapshot cleared.
   - `ConsoleReplicatedVars`.
4. Then accept `Tick` at about 10-30 Hz, echo position by sending `EntityPosition` / `Entities` for the player to *other* subscribers, and keep subscriptions updated with `GroupEnter` and `GroupLeave` as the player moves.

Which basePlayer fields the client strictly needs is client-side logic and has not been verified.
Settle it with a capture of vanilla traffic (§7).

---

## 6. Network groups (visibility)

`Network.Visibility.Manager` and `Group` (`net/Network.Visibility/*.cs`) split the world into a grid of
groups, and each `Networkable` belongs to one of them.

- A player's `Subscriber` is subscribed to the groups within range. Range comes from `EntityNetworkRange` (`net/EntityNetworkRange.cs`) and server occlusion.
- Entering a group produces `GroupEnter` and then that group's entities as `Entities`. Leaving produces `GroupLeave` and `GroupDestroy`, and the client drops the group's entities [inferred].
- An entity that changes group sends `GroupChange` to the subscribers of its *new* group. The recipients that lose sight of it get `EntityDestroy` through `OnNetworkSubscribersLeave` (`BaseNetworkable.cs:1435-1465`).
- `BaseNetworkable.LimboNetworkGroup` holds dead or disconnected players (`BasePlayer.cs:11466`).

---

## 7. Open items and next steps

- **The RakNet layer.** Get the protocol-version byte, the MTU and the security flag of Facepunch's `RakNet.dll`. They are native and not in managed code. Next step: capture a vanilla client connecting to `staging-25675327` started with `+server.encryption 0`.
- **Client-side behaviour.** The order of the client's `World` request and its `Ready`, and whether it checks `Approval.checksum` or `version`, need the client Assembly-CSharp or a capture.
- **A headless client against a vanilla server needs a real Steam ticket** (§3, Auth_Steam). The plan:
  1. Run steamworks on a Rust-owning account.
  2. Call `GetAuthSessionTicket` (the Web API identity variant is *not* what `BeginAuthSession` wants [inferred]).
  3. Send the ticket at GiveUserInformation field 7.
- **`ProtoBuf.Entity` / `BasePlayer` minimum field set** for our server to make a real client spawn. This depends on the protobuf work in research/09.
- **SyncVar / PackedSyncVar (167/168).** A per-second limit exists (`maxpacketspersecond_syncvar`), but `ServerMgr.OnNetworkMessage` has no case for them. That is worth checking before a client sends them.
