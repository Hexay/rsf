# 05 — Web research: protocol, auth/anti-cheat, legal, update cadence

Scope: feasibility of a from-scratch Rust-language server for Facepunch's *Rust* that **unmodified**
game clients can join. Research date 2026-10-17.

Confidence tags used throughout:
- **[V]** verified from a cited page this session
- **[S]** secondary source (hosting-company blog / forum), plausible but not first-party
- **[U]** unverified — from prior knowledge or inference; confirm against a decompiled client/server

---

## 0. Bottom line

| Question | Answer |
|---|---|
| Is the wire protocol publicly documented? | Partially. Facepunch's own **RustRelay** wiki page documents the message-type byte offset and payload layout of 7 message types [V]. Facepunch publishes generated **ProtoBuf classes** (`Facepunch/Rust.Polyfill`) [V]. Handshake/auth/tick/RPC semantics are undocumented. |
| Can unmodified clients join a non-EAC server? | Only if the player launches `RustClient.exe` (EAC-less binary shipped with the game) instead of the normal EAC-wrapped launch [V-ish: Facepunch support article title + hosting docs]. Normal launch path expects EAC handshake. |
| Can a third-party server run EAC? | Effectively no. Server-side EAC runs through Epic Online Services with Facepunch's product credentials embedded in the official dedicated server ("EAC: Verify ID token" kicks) [S]. A reimplementation cannot legitimately obtain those. |
| Will it appear in the in-game server browser? | No. Listing requires `server.encryption 2` and `server.secure true` [S, multiple hosts]. Direct connect via F1 `client.connect ip:port` still works [S]. |
| Legal? | Facepunch ToS forbids reverse engineering/decompiling "unless you are specifically allowed by applicable law" [V]. No precedent found of a tolerated (or DMCA'd) third-party Rust server. Gray area; Minecraft-style tolerance is **not** established. |
| Maintenance burden? | High. Monthly forced update (first Thursday) changes the network protocol number; old servers are rejected with "Wrong Connection Protocol" [S]. Every month: re-diff protobufs, message enums, prefab/StringPool IDs. |

Feasibility verdict: **technically feasible for a private/insecure, direct-connect, RustClient.exe
audience; infeasible for the public browser or EAC-secured play; legally untested and ToS-adverse.**

---

## 1. Network protocol

### 1.1 Transport
- **RakNet (Facepunch fork) historically.** Garry Newman, 2016: Rust uses RakNet via a C++→C#
  wrapper; server and client share one codebase split by `SERVER`/`CLIENT` defines [V].
  https://garry.net/posts/rusts-networking
- **Steam Networking ("swnet") replacement.** Elevator Update devblog: "I've been secretly working on
  a networking replacement for RakNet… RakNet no longer being maintained… lots of exploits."
  Enabled with `-swnet` + `-queryport`; "Clients will automatically choose the correct protocol
  when connecting to servers"; RakNet to be kept "for a long time" [V].
  https://rust.facepunch.com/news/elevator-update?category=devblog
- Prototype 17 devblog: planned default switch to Steam Networking late Nov/early Dec 2022 [V];
  reportedly postponed to Jan 2023 [S]. https://rust.facepunch.com/news/prototype-17
- Facepunch commit added `server.netprotocol` convar reporting `rak` or `sw` [V].
  https://commits.facepunch.com/427357
- Feb 2023: mandatory separate `server.queryport` (Steam query no longer piggy-backs on game port),
  groundwork for multithreaded networking (`-networkthread`) [V/S].
  https://www.corrosionhour.com/rust-multithreaded-networking-change/ ,
  https://wiki.facepunch.com/rust/Creating-a-server
- **Current (2026) default: NOT verified.** Could not confirm whether swnet became default or RakNet
  remains. Must check `server.netprotocol` on a live vanilla server. [U]

Implications:
- If **swnet**: transport = Valve SteamNetworkingSockets (open-source GameNetworkingSockets exists;
  Rust bindings feasible). Connection-level crypto/reliability is handled by the library; the hard
  part is the Steam relay/identity layer when the client connects by IP. [U]
- If **RakNet**: need a RakNet-compatible reliability layer. Pure-Rust RakNet crates exist
  (`rak-rs`, `ruknet`, `rust-raknet`) but target vanilla/Bedrock RakNet; Facepunch patched their fork
  (exploit fixes, query passthrough) so wire-compat is not guaranteed [V crates exist; U compat].
  https://docs.rs/rak-rs , https://lib.rs/crates/ruknet , https://docs.rs/rust-raknet/

### 1.2 Message framing (first-party, RustRelay)
Facepunch's RustRelay feature forwards server packets to an HTTP/WebSocket endpoint. Its wiki
documents [V] (https://wiki.facepunch.com/rust/RustRelay):
- Each packet starts with a type byte; **subtract 140** to get the message type
  (i.e. RakNet `ID_USER_PACKET_ENUM`-style offset — inference [U]).
- Documented types:

| # | Name | Payload |
|---|---|---|
| 5 | Entities | `[uint32 reserved][protobuf Entity]` |
| 6 | EntityDestroy | `[uint64 id][byte mode]` |
| 9 | RPCMessage | `[uint64 id][uint32 rpcId]…` |
| 10 | EntityPosition | `[uint64 id][f32 x,y,z][f32 rx,ry,rz][f32 time][opt uint64 parent]` |
| 11 | ConsoleMessage | `[uint32 len][utf8]` (encrypted in relay) |
| 12 | ConsoleCommand | `[uint32 len][utf8]` (encrypted in relay) |
| 13 | Effect | `[protobuf EffectData]` |

- Other values 1–4, 7–8, 14–28 "are valid but carry nothing you need to handle" (for relay
  consumers) → the enum has ~28+ entries [V]. Names of the rest (Welcome/Auth/Approved/Ready/Tick/
  GiveUserInformation/GroupEnter/GroupLeave/VoiceData/EAC/DisconnectReason, etc.) are [U] — recover
  from `Facepunch.Network.dll`.
- Entity IDs are **uint64** (NetworkableId) [V].
- Relay also posts **Snapshot**, **MapSnapshot**, **Manifest** (prefab metadata JSON) and
  **StringPool** (JSON) endpoints — confirms prefab/string pooling is a first-class concept and that
  pooled IDs are server-instance data [V].
- Relay crypto (not client-wire crypto): X25519 ECDH → SHA256 → AES-256-GCM,
  `[type][12B nonce][ct][16B tag]` [V].

### 1.3 Serialization: ProtoBuf
- Wiki: "a Protobuf class represents exactly what data will get sent when networking to and from the
  client"; entities send a subset (pos/rot/health), not inventory/runtime data [V].
  https://wiki.facepunch.com/rust/Protobuf
- **`Facepunch/Rust.Polyfill`** (GitHub, NuGet `Rust.Polyfills` 0.0.3, 2026-06-26): Facepunch-published
  auto-generated ProtoBuf C# classes from the game's `.proto` definitions (`Rust.Data/generated/`),
  plus Unity type polyfills, "intended to be updated with each protocol change", with CI
  auto-update [V]. Purpose: deserialize raw packets outside Unity. Notice: "respect Facepunch
  Studios' terms of service and intellectual property" — **no permissive license** [V].
  https://github.com/Facepunch/Rust.Polyfill , https://www.nuget.org/packages/Rust.Polyfills/0.0.3
  → This is the single biggest enabler: schema for `ProtoBuf.Entity` (BaseNetworkable, BaseEntity,
  BaseCombat, BuildingBlock, …) can be regenerated monthly instead of decompiled. Note: Facepunch's
  protobuf codegen is custom (pooled, delta-capable `SerializeDelta`/`Pool` patterns) — whether the
  wire is plain proto3/proto2-compatible must be tested [U].

### 1.4 Network groups / visibility
- Not documented publicly. Known from modding (Oxide/Carbon) that the server partitions the world
  into a grid of network groups and sends Entities/EntityDestroy as players subscribe/unsubscribe
  [U]. Group cell size, layers, and the GroupEnter/Leave messages must be reverse-engineered.

### 1.5 StringPool / prefab IDs
- Prefab paths are hashed to `uint32` IDs (StringPool); clients resolve them against their own asset
  bundles [U, corroborated by Relay `/api/StringPool` + `/api/Manifest`]. A reimplementation must ship
  a prefab-ID table extracted from game data per update — IDs must match the client exactly.

### 1.6 Compression / encryption (client wire)
- `server.encryption` levels 0/1/2; must be **2** for browser listing [S].
  https://physgun.com/help/game-hosting/rust/getting-your-rust-server-on-the-server-list/
- What levels 1/2 actually do (which message types, cipher, key derivation from the auth ticket/EAC)
  is **not public** [U]. Reportedly encryption keys tie into the EAC/auth handshake, so a non-EAC
  server running encryption 0 is the realistic target [U].
- Compression: no public info found [U].

### 1.7 Demo (.dem) format
- `record`/`demo.play`; server-side "full server demos" (`demo.full_server_demo`,
  `demo.upload_url`) exist but "don't currently have a player" [V].
  https://wiki.facepunch.com/rust/Demos
- Format undocumented; demos are believed to be recorded network packet streams [U] — if so, a
  client demo is an excellent **offline protocol corpus** (captures exactly what the server sent).

### 1.8 Existing open-source work
- **No from-scratch Rust server reimplementation found** (searched GitHub/web).
- No public Rust-game packet sniffer/proxy found under "RustProxy" etc.
- **Rust+ companion protocol** is separate (WebSocket + protobuf on `app.port` 28082, FCM pairing);
  well covered by community libs (e.g. `kunihir0/rustplus` Rust crate, `HandyS11/RustPlusApi`) [V
  exist]. Irrelevant to game-client compat but cheap to implement later.
  https://github.com/HandyS11/RustPlusApi
- Rust Legacy (pre-2014 game) needed a Facepunch-issued master key; no emulator found [S].
  https://steamcommunity.com/app/252490/discussions/0/613937943142022832

---

## 2. Authentication & anti-cheat

### 2.1 Steam auth
- Clients send a Steam session ticket; server validates with Steam (`BeginAuthSession`-style
  GameServer API) [U, standard Steamworks; Rust servers log on anonymously as app 258550 per
  SteamCMD usage]. A Rust-language server can do this via Steamworks SDK bindings (`steamworks` crate).
  Feasible, low risk technically. `server.secure false` also disables Steam ban handling [S].
- Family-share disabled for Rust [V-title]
  https://support.facepunchstudios.com/hc/en-us/articles/360017881798-Rust-Steam-family-share-disabled

### 2.2 EasyAntiCheat
- Server convars: `server.secure`, `server.eac`, `server.encryption`; to disable EAC:
  `server.secure 0`, `server.eac 0`, `server.encryption 0` [S].
  https://www.kinetichosting.com/articles/rust/basics/how-to-disable-eac-for-rust-servers
- "Your server is now joinable by users without EAC installed or enabled" [S].
  https://help.akliz.net/docs/turning-off-eac-on-your-rust-server
- Facepunch support: "Launching Rust with EAC disabled (RustClient.exe)" — the EAC-less binary;
  "you will only be able to connect to unsecure servers" [V title / S quoted text, page 403'd].
  https://support.facepunchstudios.com/hc/en-us/articles/15041503601437-Launching-Rust-with-EAC-disabled-RustClient-exe
- One host claims an EAC-launched (secure) client is **rejected** by an insecure server [S, unconfirmed].
  If true, players must deliberately run RustClient.exe — a UX hurdle but no client modification.
- Server-side EAC uses Epic Online Services ID tokens ("Kicked: EAC: Verify ID token
  NoToken/ConnectInvalidToken"; `+server.anticheattoken 0` workaround) [S].
  https://umod.org/community/rust/55175-kicked-eac-verify-id-token-notoken
  → requires Facepunch's EOS/EAC credentials. **Blocker** for secure mode: reimplementation can't
  host EAC legitimately. Embedding Facepunch's server-side EAC module/credentials would be
  redistribution of their property + possible anti-cheat-circumvention claims.
- Linux/Proton note: EAC-less clients can't join EAC servers [S].

### 2.3 Handshake / version check
- Server kicks mismatched clients: "their protocol is 2322 not 2321" → "Wrong Connection Protocol:
  Server/Client update required!" [S]. Protocol is an integer bumped on (at least) each monthly
  update; it's in the client's connect/approval packet [U on exact packet].
  https://gamever.io/knowledge-base/how-to-fix-wrong-connection-protocol-in-rust
- Expected handshake shape [U]: transport connect → server Welcome/requests user info → client
  GiveUserInformation (protocol, steamid, name, branch, auth ticket) → Steam ticket validation (+EAC
  if secure) → Approved (map seed/size/url, world info, encryption level) → client loads map → Ready
  → server spawns player, sends Entities for subscribed groups.

### 2.4 Server browser
- In-game list requires encryption 2 + secure [S]; Community vs Modded list split by Facepunch
  guidelines [S]. Browser data comes from Steam master server queries on `server.queryport` [V port
  requirement]. An insecure reimplementation will be **direct-connect only** (F1 `client.connect`)
  [S]. https://shockbyte.com/help/knowledgebase/articles/rust-server-not-showing-in-community-modded-list

---

## 3. Legal / ToS

- **ToS (facepunch.com/legal/tos, fetched page shows last updated 15 July 2025; a search snippet
  claims 28 Apr 2026 — re-check):** may not "modify, merge, distribute, translate, reverse engineer,
  decompile or attempt to obtain or use source code of the Facepunch Services unless you are
  specifically allowed by applicable law" [V]. Also bans making "cheats, exploits, automation
  software, … extraction tools" [V] — a packet-capture/asset-extraction toolchain could be argued
  to fall under "extraction tools". Community servers are deferred to the Server Guidelines;
  mods/standalone tools to the Modding Guidelines [V]. https://facepunch.com/legal/tos
- **Server Guidelines (facepunch.com/legal/servers):** don't call it official / impersonate; don't
  bypass DLC ownership ("Players must be able to freely and unconditionally access their validly
  purchased Facepunch DLC") — a reimplementation **must implement DLC/skin ownership checks**;
  sanctions = delisting, "serious or repeated breach… may result in a game ban" [V]. Nothing about
  server software provenance or reverse engineering [V].
- **Modding Guidelines (facepunch.com/legal/modding):** mods allowed, may be sold; "You can
  distribute your Mod but you can't distribute the underlying Game or other Facepunch property";
  don't put mods using Facepunch IP into third-party products [V]. A from-scratch server that ships
  **no** Facepunch code/assets but loads prefab IDs/map data at runtime from the user's install is
  the defensible shape.
- **Oxide/Carbon** are tolerated: they patch/inject the official server (Harmony) rather than replace
  it; Facepunch even ships Oxide-friendly hooks and a "modded" list category [S/U]. That tolerance
  does **not** extend by precedent to a clean-room server.
- **Interoperability exemptions:** EU Software Directive Art. 6 / US DMCA §1201(f) permit RE for
  interoperability of an independently created program under conditions; ToS clause expressly
  carves out "allowed by applicable law" [V clause; legal analysis U — get counsel].
- **DMCA history:** no Facepunch DMCA against a server emulator found; Facepunch is reported to take
  "a heavier stance" on copyright in cheat repos [S]. Absence of evidence ≠ tolerance.
- Practical risk vector: Facepunch can't easily stop direct-connect play, but can (a) game-ban
  operators under the server guidelines, (b) change the protocol, (c) DMCA repos containing
  extracted assets/IDs/decompiled code. Keep extracted data out of the repo; generate at build/runtime.

---

## 4. Update cadence

- Monthly update on **first Thursday, 19:00 UK time**; forces a wipe on every server; the update
  "changes the network protocol" so all servers must update [S].
  https://www.gameserverkings.com/knowledge-base/rust/wipe-day-guide/ ,
  https://www.corrosionhour.com/rust-updates/
- Mid-month hotfixes can also bump the protocol (historical 2137→2138 forum threads) [S].
- Remaining 2026 force wipes: Nov 5, Dec 3 [S].
- Implications for a reimplementation:
  1. Protocol number + every protobuf schema + message enum + RPC name hashes + prefab StringPool
     IDs + item definitions + loot tables can shift monthly. Need an automated per-update pipeline:
     pull SteamCMD build 258550 → regenerate protos (or consume `Rust.Polyfill`) → extract prefab
     table/item defs → diff → bump. Target turnaround: hours, since players can't join until done.
  2. Gameplay logic (building, decay, AI, electricity, vehicles, monuments, procgen map) is
     closed-source C#/Unity; reproducing it faithfully is the dominant cost, and it drifts monthly.
  3. Procedural maps: client generates terrain from seed+size using its own code, so the server must
     produce bit-identical world data (heightmap/splat/topology) or serve a custom `.map` via
     `levelurl` [U] — the map pipeline is a major sub-project.
  4. Physics/hit validation (projectiles, melee, antihack) must match client expectations closely
     enough to avoid desync — no reference spec.

---

## 5. Blockers ranked

1. **EAC/secure mode** — unattainable legitimately → no browser listing, RustClient.exe-only players.
2. **Legal** — ToS anti-RE clause; relies on interoperability exemptions; untested.
3. **Gameplay parity** — enormous closed-source surface, monthly drift.
4. **Undocumented handshake/encryption/groups** — solvable by RE (client demos, RustRelay, Polyfill
   protos, decompiling the free dedicated server — itself the ToS-sensitive part).
5. **Transport ambiguity** (RakNet fork vs SteamNetworkingSockets) — verify `server.netprotocol` first.

## 6. Recommended next verification steps
- Run vanilla dedicated server, read `server.netprotocol`; capture loopback traffic with
  `-swnet`/RakNet to fix the transport.
- Test: does the normal (EAC) launch connect to a `server.secure 0` vanilla server? Does
  RustClient.exe connect? This decides the player UX.
- Enable RustRelay locally to get a first-party decoded packet stream + StringPool/Manifest dumps.
- Clone `Facepunch/Rust.Polyfill`; check whether its generated serializers are wire-compatible with
  `prost` given hand-written `.proto` reconstructions.
- Legal: obtain an opinion on EU/US interoperability exemption vs ToS before publishing anything.
