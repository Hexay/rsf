# 10 — Transport: RakNet fork vs Steam Networking (build 25675327)

Goal: pick the wire transport a vanilla Rust client will speak to our from-scratch server (and that
our headless client must speak to a vanilla server), and say how much of `acacia-raknet` carries over.

Legend: **[read]** = seen in decompiled code, PE exports/strings, or disassembly this session.
**[inf]** = inferred (reasoning or RakNet 4.x source knowledge, not verified against these bytes).
**[web]** = from a cited web source.

Sources on disk (gitignored, never commit):
- `out/decomp/raknet/` (Facepunch.Raknet.dll), `out/decomp/steamnet/` (Facepunch.SteamNetworking.dll),
  `out/decomp/net/` (Facepunch.Network.dll), `out/decomp/acs/{Bootstrap,ServerMgr,ConVar.Server}.cs`
  (from Assembly-CSharp.dll, `ilspycmd -t <type>`).
- Native: `C:\rust-builds\staging-25675327\RustDedicated_Data\Plugins\x86_64\RakNet.dll` (299,520 B);
  client copy `...\steamapps\common\Rust\RustClient_Data\Plugins\x86_64\RakNet.dll` (312,656 B).
  Disassembled with Strawberry `objdump -d -M intel`; strings via a small `py -3` scanner.

## TL;DR

1. **Default transport on this build is RakNet** [read]: `Bootstrap.cs:120-135` — `-swnet` → Steam
   Networking (direct UDP), `-sdrnet` → Steam Networking over SDR relay (FakeIP), `-raknet` or no
   switch → `Facepunch.Network.Raknet.Server`. Facepunch announced a switch to SWNET as default in
   Nov 2022 [web: prototype-17], but this build still defaults to RakNet. `server.netprotocol`
   returns `"rak"` / `"sw"` (`Server.ProtocolId`), and it is advertised in Steam gametags as `pt<id>`
   (`ServerMgr.cs:1825`).
2. **Facepunch's RakNet is stock RakNet 4.x (RNS2-era, ≈4.081), stripped to a 36-function C API,
   no security plugin, protocol version 6, max MTU 1400, 10 internal addresses** [read]. Wire is
   essentially Bedrock's RakNet minus Mojang's tweaks. `acacia-raknet` is ~85–90% reusable as-is;
   the differences are a handful of constants plus a channel/priority API.
3. **Steam Networking path** is `ISteamNetworkingSockets` via Facepunch.Steamworks → `steam_api64` →
   the Steam client's built-in implementation (no `steamnetworkingsockets.dll` shipped) [read].
   Configured `AllowWithoutAuth=2`, `Unencrypted=2` [read], so direct-IP SWNET is plaintext and
   cert-less on the wire; Valve's open-source GameNetworkingSockets (GNS) should interoperate [inf].
   SDR mode is not reimplementable (Valve relays + signed certs).
4. **Recommendation:** implement RakNet first by generalising `acacia-raknet` (≈3–5 dev-days to a
   loopback-interop-tested transport). Defer SWNET; if ever needed, bind GNS via
   `game-networking-sockets` crate rather than reimplementing.

## 1. Facepunch.Raknet.dll (managed wrapper)

### P/Invoke surface [read: `Native.cs`]
`NET_Create/Close`, `NET_StartClient(nw, host, port, retries, retryDelay, timeout)`,
`NET_StartServer(nw, ip, port, maxConnections)`, `NET_LastStartupError`, `NET_Receive`,
`NET_GetReceiveBufferSize`, `NETRCV_{GUID,Address,Port,RawData,LengthBits,UnreadBits,ReadBytes,SetReadPointer}`,
`NETSND_{Start,WriteBytes,Size,Broadcast,Send}`, `NET_CloseConnection`, `NET_GetAddress`,
`NET_GetStatistics[String]`, `NET_Get{Average,Last,Lowest}Ping`, `NET_SendMessage` (unconnected
raw datagram), `NETSND_ReadCompressedFloat`. Native also exports (unused by the wrapper)
`NET_GetGUID`, `NET_LimitBandwidth`, `NETSND_{Read,Write}Compressed{Int32,Int64,Float}` [read: objdump exports].
All plain C ABI → **we can drive the real RakNet.dll from a Rust test via `libloading`** (see §5).

`RaknetStats` mirrors stock `RakNetStatistics` (7 metrics, 4 priorities) [read].

### Startup parameters
| Item | Value | Evidence |
|---|---|---|
| Server max connections | 1024 | `Server.cs:27` `Peer.CreateServer(ip, port, 1024)` [read] |
| Server Startup | `Startup(1024, SocketDescriptor{port, ip, family=2 /*AF_INET*/}, 1, threadPriority=-99999)` | `NET_StartServer` @0x180001f60: `mov word [sd+0x22],2`, `0xfffe7961` [read]; arg meaning [inf] |
| Server post-start | vcall(+0x128, true), vcall(+0x158, true), vcall(+0x208, 10000), `SetMaximumIncomingConnections(1024)` | same function [read]; likely `SetLimitIPConnectionFrequency(true)`, `SetOccasionalPing(true)`, a 10 s timeout setter [inf] |
| IPv6 | not used — IPv4 sockets only | AF_INET in both start functions [read] |
| Client connect | `Connect(host, port, password=NULL, len=0, publicKey=NULL, socketIdx=0, attempts=12, 400 ms, timeout=0→default)` | `Client.cs:25` `CreateConnection(strURL, port, 12, 400, 0)`; `NET_StartClient` @0x180001e60 passes null/0 for password & key [read] |
| Password | **none** (no incoming password set, client sends none) | [read] for client; [inf] for server (no `SetIncomingPassword`-shaped call) |
| Offline ping response | none set (no export to set it); server browser uses Steam A2S on the query port | [inf] |
| MTU candidates | `{1400, 1200, 576}` (stock: `{1492, 1200, 576}`) | `.rdata` file off 0x36168, immediately after `OFFLINE_MESSAGE_DATA_ID` @0x36158: `78050000 b0040000 40020000` [read]; that this is `mtuSizes[]`/`MAXIMUM_MTU_SIZE=1400` [inf, strong] |
| Protocol version | **6** (`RAKNET_PROTOCOL_VERSION`, same as stock 4.x) | open-request-1 handler @0x18000dd0c `cmp byte [r15+0x11],6`; else sends `0x19, 6, magic, guid` [read] |
| Magic | stock `00ffff00 fefefefe fdfdfdfd 12345678` | [read] |

Source paths in strings: `D:\a\Facepunch.Raknet\Facepunch.Raknet\src\Raknet\{RakPeer,ReliabilityLayer,BitStream,RakNetSocket2,DS_RangeList,RakString}.cpp` — a GitHub-Actions build of a repo named `Facepunch.Raknet` [read]. No public repo found [web search, none]. RTTI shows only `RakPeer`, `RakNetSocket2`, `RNS2_Windows/Berkley` — no `TCPInterface`, plugins, or `cat::` (libcat security) classes [read], i.e. `LIBCAT_SECURITY=0`.

Client and server `RakNet.dll` differ by **7 bytes plus an appended Authenticode signature** (`cmp -l`) [read] → identical code on both ends. (Note: the installed client was updated 2026-10-17, newer than staging-25675327 of 2026-10-02.)

### How packets are sent [read: `Peer.cs`, `Server.cs`, `Client.cs`, `Network/SendInfo.cs`]
- `SendMethod` → RakNet reliability: `Reliable→RELIABLE_ORDERED(3)`, `ReliableUnordered→RELIABLE(2)`,
  `Unreliable→UNRELIABLE(0)`. Sequenced reliabilities are never used.
- `Priority` → RakNet: `Immediate→IMMEDIATE_PRIORITY(0)`, `Normal→MEDIUM_PRIORITY(2)`. Priority is
  sender-local scheduling, not on the wire.
- Ordering channel = `SendInfo.channel` (sbyte, default 0). Non-zero call sites not audited; the SWNET
  path configures 3 lanes, so channels 0–2 are plausible [inf].
- Every send is one `NETSND_Start` + `WriteBytes` + `Send(guid, prio, rel, channel)`; broadcasts are
  per-connection loops in managed code (`Server.ProcessWrite`).
- App message id = `140 + Message.Type`; ids `<140` are RakNet-internal. Server handles 19/21/22,
  client 16/17/20/21/22/23 (`HandleRaknetPacket`). Payload after the id byte may be app-encrypted
  (`BaseNetwork.Encrypt/Decrypt`, `Message.EncryptionPerType`) — above the transport.
- Receive guards: server drops >4 MiB messages and non-byte-aligned bit lengths; kicks on
  `Server.MaxPacketsPerSecond` ("Packet Flooding"). Client disconnects on `type-140 > 28`.
- Client pins `Connection.guid` to the **server's RakNetGUID** from `CONNECTION_REQUEST_ACCEPTED` and
  drops app packets whose guid differs → our server GUID must be stable per process.
- Kick = reliable-unordered `DisconnectReason` string (immediate) then `CloseConnection`.

## 2. Wire comparison: Facepunch RakNet vs stock 4.x vs Bedrock (acacia-raknet)

Bedrock's RakNet is Mojang's build of the same RakNet 4.x codebase; Facepunch's is a near-stock
4.x. So most layouts are identical by construction.

| Area | Facepunch (this build) | Bedrock / acacia-raknet | Action |
|---|---|---|---|
| Protocol byte in OCR1 | 6 [read] | 11 (`ServerConfig::new`, `types.rs:20`) | config value already exists |
| Max MTU | 1400; client tries 1400/1200/576 [read/inf] | `max_mtu: 1492`, client `[1492,1200,576]` | set via config |
| OCR1 padding / MTU inference | stock (pad to MTU−28) [inf] | same | none |
| Reply 1 | `06, magic, guid, hasSecurity=0, mtu u16` [inf] | same; acacia adds optional cookie (Bedrock 11) | set `cookies: false` — a stock-6 client never echoes a cookie |
| Request 2 / Reply 2 | `magic, serverAddr, mtu, guid` / `magic, guid, clientAddr, mtu, doSecurity=0` [inf] | same | none |
| Incompatible protocol | `19, 6, magic, guid` [read] | `incompatible_protocol()` same layout | none |
| `ID_CONNECTION_REQUEST` | `09, guid, time u64, doSecurity=0` (+ empty password) [inf] | same | none |
| `CONNECTION_REQUEST_ACCEPTED` internal address list | **10** entries (loop `mov edi,0xa` @0x18000bee3 after writing `0x10`, client addr, u16 index) [read] | **20** (`connected.rs:14`) | make count a config; a stock client reads a fixed 10, so 20 would shift its timestamp reads [inf] |
| `NEW_INCOMING_CONNECTION` | 10 addresses [inf, same constant] | 20 written; parser is lenient | same config |
| SystemAddress encoding | IPv4 `4, ~ip, port BE` | same | IPv6 never needed |
| Unconnected ping/pong | stock pong `1c, time, guid, magic, <raw response bytes>` (likely empty) [inf] | pong writes `u16 len + MOTD` (`unconnected_pong`) | make pong payload raw bytes; Rust's browser uses A2S, not RakNet ping |
| Datagram header (0x80 data / 0xC0 ACK / 0xA0 NAK, u24 LE seq) | stock 4.x sliding-window, no B/AS, no timestamps [inf] | same | none |
| Frame header (3-bit reliability, split flag, bit length u16 BE, u24 reliable/sequence/order idx, u8 channel, split `u32 count, u16 id, u32 index`) | stock [inf] | same (`datagram.rs`) | none |
| Ordering channels | 32 (`NUMBER_OF_ORDERED_STREAMS`, string "internalPacket->orderingChannel >= NUMBER_OF_ORDERED_STREAMS") [read] | `CHANNELS = 32` | expose channel in public send API |
| ACK/NAK range list | stock `DS_RangeList` (strings present) [read]; byte layout [inf] | u16 count, (bool single, u24 min[, u24 max]) | verify in FFI loopback |
| Connected ping/pong, disconnect (0x00/0x03/0x15) | stock; occasional ping enabled [inf] | implemented | none |
| Timeout | 10 s default [inf] | `idle_timeout: 10s` | none |
| Security / encryption | none at RakNet layer [read: no libcat] | none | none |
| Split limits | stock has no small cap; Rust server accepts ≤4 MiB messages [read] | `RecvLimits::SERVER` 512 parts (~700 KB) | raise server limit to ~3,100 parts (4 MiB / ~1,360 B) |
| IP connection frequency limit | likely on (`ID_IP_RECENTLY_CONNECTED`, 100 ms) [inf] | acacia has 0x1a constant | matters only for swarm tests vs vanilla: stagger connects |

### Reuse verdict for `acacia-raknet`
Reusable as-is (sans-IO design, `wire/*`, `reliability/{send,recv,congestion}`, `conn.rs`,
`server/{handshake,schedule}`, `client.rs` state machine, tests): ~85–90% of its 3.1 kLOC.
Changes needed (all small, all config/API, no protocol rewrite):
1. `internal_address_count` config (10 for Rust, 20 for Bedrock) in `wire/connected.rs`.
2. Pong payload as opaque bytes (Bedrock: u16-prefixed MOTD; Rust: empty).
3. Profile presets: `protocol_version 6`, `max_mtu 1400`, `mtu_sizes [1400,1200,576]`, `cookies false`.
4. Public send API taking `(reliability, channel)` (+ optional immediate flag for scheduling);
   today `Server::send`/`Client::send` hardcode channel 0 (`server/mod.rs:117`, `client.rs:87`).
5. Server split limits configurable per profile (4 MiB).
6. Drop Bedrock wording (`0xfe` batch docs, `MCPE` motd) from the generic crate.
Recommended shape: extract a flavour-neutral `raknet` crate (in acacia or here) with
`Profile::{Bedrock, Rust}`; depend on it via git/path. Avoid a silent fork.

## 3. Steam Networking path

[read: `out/decomp/steamnet/Facepunch.Network/SteamNetworking.cs`]
- API: Facepunch.Steamworks `SteamNetworkingSockets` (ISteamNetworkingSockets v012 per client
  metadata strings `SteamAPI_SteamNetworkingSockets_SteamAPI_v012`). Neither client nor server ships
  `steamnetworkingsockets.dll`; the implementation lives in the Steam client/`steamclient64` loaded
  via `steam_api64.dll` [read: plugin dirs].
- Server `-swnet`: `CreateNormalSocket(NetAddress(ip, port))` — plain UDP on the game port.
  `-sdrnet`: `CreateRelaySocketFakeIP(0)` — Valve SDR relays, FakeIP; `LimitConnectionsPerIP()` false.
- Both ends set `AllowWithoutAuth = 2` ("don't attempt authentication, or complain if peer is
  unauthenticated") and `Unencrypted = 2` ("allowed, and preferred"; requires peer to also allow)
  [read + web: steamnetworkingtypes.h]. So a direct `-swnet` connection is **unauthenticated and
  plaintext**; identity/SteamID auth happens at the Rust app layer (auth ticket), not in the transport.
- Send-rate clamps 1 MiB/s min=max, server send buffer 4 MiB, 3 lanes with priorities `{1,0,1}`,
  weights `{4,1,1}`; server puts Immediate+(Unreliable|ReliableUnordered) on lane 1, else lane=channel.
  `SendType`: Unreliable→`Unreliable|NoDelay`, else `Reliable`; Immediate adds `NoNagle`.
- Client: `ConnectNormal(NetAddress.From(host, port))` — direct UDP (a FakeIP address would route via SDR).
- Open-source GNS is "kept in sync with the Steam code" and is the same API subset [web: GNS README];
  wire interop for direct-IP, cert-less, unencrypted connections is expected but **unverified** [inf].
  Lanes and the unencrypted mode exist in GNS ≥1.4.
- Rust bindings: `game-networking-sockets` / `-sys` 0.3.0 (hussein-aitlahcen/gns-rs) [web: crates.io];
  `steamworks` crate (needs Steam running). Pure-Rust reimplementation of GNS's protocol
  (protobuf-framed handshake, SNP segments, lanes) would be weeks of work.

### Which transport does the client use for `connect ip:port`?
- Server side is decided: default RakNet [read]. The server advertises `pt<ProtocolId>` (`ptrak`/`ptsw`)
  in Steam gametags [read: `ServerMgr.cs:1825`], and `server.netprotocol` help says "clients must
  match this to connect" [read: `ConVar.Server.cs:1383`].
- The client is IL2CPP with obfuscated names (hash-like identifiers in `global-metadata.dat`); it has
  no `-swnet`/`-raknet` strings and contains both `Facepunch.Network.Raknet.Client` and
  `SteamNetworking.Client` [read]. Most likely it picks the transport from the server's `pt` tag
  (server-browser data or an A2S query to the query port), falling back to RakNet [inf — not readable
  without IL2CPP dumping]. Consequence for our server: **answer Steam/A2S queries with gametags
  containing `ptrak`** (and register with the master server) or a direct connect may try SWNET.
  Verify with test 5c below.

## 4. Recommendation

**Implement RakNet first, via a `Profile::Rust` of acacia-raknet.**
- It is the vanilla default, it is stock 4.x (well understood), acacia already implements >85% with
  tests, and it needs no Steam runtime. SWNET would add a C++/OpenSSL/protobuf dependency (GNS) and
  an unverified interop risk, for a mode servers must opt into.
- Effort: generalise acacia (§2 list) 1–2 days; tokio driver + `rust-net` transport trait in
  `crates/` 1 day; FFI interop harness against the real RakNet.dll 1–2 days. **≈3–5 dev-days.**
- SWNET later (only if Facepunch flips the default or a client refuses `ptrak`): wrap
  `game-networking-sockets`, ≈3–5 days incl. interop testing against `-swnet` vanilla.
- Do not attempt `-sdrnet`.
- Out of scope here but on the critical path next: Rust app-layer handshake + encryption
  (`BaseNetwork.Encrypt`, `Connection.encryptionLevel`, `ServerMgr` approval) — transport-independent.

## 5. Test plan

1. **Golden bytes (unit, no game).** For every offline/handshake packet in the Rust profile, assert
   exact bytes: OCR1 len = MTU−28 with byte[17]=6; Reply1 with `hasSecurity=0`; Accepted with 10
   addresses; incompatible-protocol reply. Property tests for frame/ACK roundtrip already exist.
2. **FFI loopback vs real RakNet.dll (headless, no RustDedicated).** `libloading` the installed
   `RakNet.dll` (path from env `RUST_SERVER_DIR`, never copied into the repo):
   a) native `NET_StartServer` ↔ our client; b) our server ↔ native `NET_StartClient`.
   Exercise: connect, 3 reliabilities × channels 0–2, 4 MiB split message, unreliable flood with
   induced loss (drop 10% in a UDP shim), graceful close (0x15), timeout (0x16). Check
   `NET_GetStatistics` resend/loss counters and that native sees `NEW_INCOMING_CONNECTION`(19).
   This pins down the [inf] items (ACK layout, time width, address count) without a game client.
3. **Passive capture of vanilla.** Run vanilla RustDedicated (default RakNet) and a real client through a
   logging UDP relay (small Rust tool in `tools/`, or `pktmon`/Wireshark). Decode 100% of datagrams
   with our parser; record handshake into `tests/fixtures/` **only if** no Facepunch payload bytes are
   retained (store headers/lengths, or keep captures under gitignored `out/`).
4. **Headless client → vanilla server.** Our client completes RakNet handshake and receives the first
   app packet (`RequestUserInformation`, id 140+n) — proves client direction.
5. **Real client → our server.** a) `connect 127.0.0.1:28015` to our RakNet server, observe first
   datagram is `05 + magic`. b) Same with a Steam-registered tag `ptrak`. c) Sniff the query port
   during `connect` to see whether the client issues an A2S query first and whether `pt` changes the
   transport (resolves the §3 inference). Follow `CLAUDE.md`: only one RustDedicated at a time,
   run in background, don't deploy while a seed-reversal capture runs.

## Sources
- Decomp: `out/decomp/raknet/Facepunch.Network.Raknet/{Native,Peer,Server,Client,PacketType}.cs`;
  `out/decomp/steamnet/Facepunch.Network/SteamNetworking.cs`; `out/decomp/net/Network/{SendInfo,SendMethod,Priority,BaseNetwork}.cs`;
  `out/decomp/acs/Bootstrap.cs:115-223`, `ServerMgr.cs:1825`, `ConVar.Server.cs:1383-1391`.
- Native: RakNet.dll export table (objdump), disassembly at 0x180001e60 / 0x180001f60 /
  0x18000bdfd / 0x18000dcfa, `.rdata` magic at file offset 0x36158.
- acacia: `C:\Users\Hexay\acacia\acacia\crates\acacia-raknet\src\{wire,reliability,server}\*.rs`, `types.rs`.
- [Rust "Prototype 17" news, 2022-11-03](https://rust.facepunch.com/news/prototype-17) — planned SWNET default, `-swnet`, query port.
- [GameNetworkingSockets README](https://github.com/ValveSoftware/GameNetworkingSockets) and
  [`steamnetworkingtypes.h`](https://raw.githubusercontent.com/ValveSoftware/GameNetworkingSockets/master/include/steam/steamnetworkingtypes.h) — AllowWithoutAuth / Unencrypted semantics.
- [crates.io search: gamenetworkingsockets](https://crates.io/search?q=gamenetworkingsockets) — `game-networking-sockets` 0.3.0 ([gns-rs](https://github.com/hussein-aitlahcen/gns-rs)).
- No public Facepunch RakNet fork found (web search).
