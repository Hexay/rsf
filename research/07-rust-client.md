# 07 — A client in Rust-lang (headless and graphical)

Date: 2026-10-17. Scope: clients that connect **only to the user's own servers** (the new Rust-lang
server, or a local vanilla `RustDedicated` running with EAC off) for load testing, protocol
conformance, or an alternative client for the user's own server.

## 0. Boundary (read first)

- **Never point any of this at official or community servers.** Facepunch ToS §3.1.v forbids
  creating or using "cheats, exploits, automation software, robots, bots, hacks ... extraction
  tools", and §3.1.iii forbids reverse engineering/decompiling "unless specifically allowed by
  applicable law" ([ToS](https://facepunch.com/legal/tos)). A non-EAC client also cannot join an
  EAC server, and trying would look like a cheat to EasyAntiCheat and risk an account ban.
- Read the ToS bot clause broadly: it covers Facepunch software even on your own machine. The
  low-risk order is: (1) the bot talks to **your own Rust-lang server**, which is your software;
  (2) to compare against vanilla, record vanilla **passively** (client demos, the official
  RustRelay feed, §2.3) rather than running a bot against `RustDedicated`; (3) running a headless
  bot against a local vanilla server with `server.secure 0 / server.eac 0 / server.encryption 0`
  ([HostHavoc](https://hosthavoc.com/wiki/game-servers/rust/disable-eac)) is a grey area. That
  last call is the user's, not something to settle in code.
- **Assets:** the Modding Guidelines say "you can't distribute the underlying Game or other
  Facepunch property" and "don't put it in other games/products"
  ([modding](https://facepunch.com/legal/modding), [servers](https://facepunch.com/legal/servers)).
  Any graphical client must load meshes, textures and audio at runtime from the user's own Steam
  install, the way OpenMW and OpenRA do, and never ship them. Gotcha: in the existing
  `rust-map-explorer/viewer/web/public/prefabs/` there are baked meshes (`meshes.bin`,
  `interiors/*.bin`) that `vite build` would copy into a deployable bundle. Keep that bundle local.
- This is not legal advice. For anything public, ask legal@facepunch.com (the contact given on the
  servers page).

## 1. Ground truth from the local installs (verified this session)

| Fact | Evidence |
|---|---|
| The client is **Unity IL2CPP** | `Rust/GameAssembly.dll` (303 MB) + `RustClient_Data/il2cpp_data/`, no `Assembly-CSharp.dll` |
| Client Unity version is 6000.3.15 (Unity 6.3) | `Rust/output_log.txt:4` |
| Network protocol string `2634.289.1` | `Rust/output_log.txt:215` |
| The **server is Mono** (managed DLLs, so ILSpy can read it) | `rust_dedicated/RustDedicated_Data/Managed/*.dll` |
| Server ships **both** transports | `Facepunch.Raknet.dll` + `Plugins/x86_64/RakNet.dll`, and `Facepunch.SteamNetworking.dll` |
| Packet encryption uses libsodium AES-256-GCM | `libsodium.dll`; strings `crypto_aead_aes256gcm_encrypt`, `EncryptionPerType` in `Facepunch.Network.dll` |
| Client assets: 3,123 files, 51.1 GB of bundles | `Rust/Bundles/{items,maps,shared,textures,ui}` + `AssetSceneManifest.json` |
| EAC loads in the client process | `output_log.txt:275 [EAC] Loading EasyAntiCheat` |

Message-type names found in `Facepunch.Network.dll` strings: `Welcome, Auth, Approved, Ready,
Entities, EntityDestroy, GroupDestroy, RPCMessage, EntityPosition, ConsoleMessage, ConsoleCommand,
Effect, DisconnectReason, RequestUserInformation, GiveUserInformation, EntityFlags,
ConsoleReplicatedVars, QueueUpdate`. Protobuf types in `Rust.Data.dll`: `PlayerTick, InputMessage,
ModelState, ClientReady, BaseNetworkable, BasePlayer, EffectData, RespawnInformation, DemoHeader`.

Transport gotcha: Facepunch announced moving the default from RakNet to Steam Networking (`-swnet`,
with a required `-queryport`) ([corrosionhour, Feb 2023](https://www.corrosionhour.com/rust-multithreaded-networking-change/)),
yet the 2026 client and server still ship `RakNet.dll`. Before writing a transport, find out which
one the server you're comparing against actually uses (ILSpy on `Facepunch.Network.dll` /
`Network.Server` selection, or a packet capture). Your own server can pick either one.

## 2. Headless protocol client

### 2.1 What a minimal client has to implement

Sequence below is inferred from the type names above plus the server's public behaviour. Confirm it
against the decompiled server (§2.4) before relying on it.

1. **Transport.** RakNet 4.x-style reliable UDP (offline ping/open-connection handshake,
   reliability/ordering channels, split packets, ACK/NAK), *or* Steam Networking Sockets. The
   app-layer id is `raknet_id = 140 + MessageType`; ids ≤140 are transport-internal
   ([RustRelay wiki](https://wiki.facepunch.com/rust/RustRelay)). Rust-lang options:
   [ruknet](https://github.com/StudioGrails/ruknet) (MIT, tokio, client+server, v0.2.0 Dec 2025,
   **no RakNet encryption**, which is fine because Rust encrypts at the app layer) and
   [rust-raknet](https://github.com/b23r0/rust-raknet) (Bedrock-oriented, partial). Expect
   Facepunch's RakNet build to differ in its protocol-version byte and MTU, so treat these as a
   starting point to fork.
2. **User info.** Server sends `RequestUserInformation`. Client replies with
   `GiveUserInformation`: protocol version, SteamID, username, OS/branch, Steam auth ticket.
   A wrong protocol makes the server send a `DisconnectReason`.
3. **Auth.** Vanilla validates the ticket through Steam (`BeginAuthSession`) and, when
   `server.eac 1`, through EAC. A real ticket means a logged-in Steam client per bot
   (steamworks-rs / `GetAuthSessionTicket`,
   [Facepunch.Steamworks wiki](https://wiki.facepunch.com/steamworks/SteamUser.GetAuthSessionTicketAsync~diff:519402)),
   which means **one owned Steam account per bot**. That makes N-bot load tests against vanilla
   impractical. **Your own server should have a `dev_auth` mode** that accepts a self-declared
   SteamID from allowlisted IPs. That single switch is what makes 1,000-bot tests possible.
4. **Approved.** An `Approval` protobuf with level/seed/size/checksum, hostname and encryption
   level. A real client generates or downloads the map here. A headless bot can skip that, or use
   the user's `rust-seed-reversal/worldgen` for terrain height when it needs to walk realistically.
5. **Encryption.** When `server.encryption > 0`, payloads for some message types are AES-256-GCM
   via libsodium (`EncryptionPerType`). Keep it at 0 for tests at first. Implement it later with
   the `aes-gcm` crate.
6. **Ready.** Send a `ClientReady` protobuf. The server starts subscribing you to network groups.
7. **Receive loop.** Decode `Entities` (`[u32 reserved][ProtoBuf.Entity]`), `EntityDestroy`
   (`u64 id, u8 mode`), `EntityPosition` (fixed layout), `RPCMessage` (`u64 uid, u32 rpcId, ...`),
   `Effect` (`EffectData`), `ConsoleMessage`, `GroupDestroy`, `EntityFlags`
   ([RustRelay](https://wiki.facepunch.com/rust/RustRelay)).
8. **Send loop.** A `Tick` carrying a `PlayerTick` (InputMessage buttons/aim, ModelState, position,
   eye position, active item) at the client tick rate. Add `RPCMessage` for actions (attack, use,
   loot) and `ConsoleCommand` for chat or commands.

Schema: Facepunch publishes generated C# protobuf classes for exactly these types in
[Rust.Polyfill](https://github.com/Facepunch/Rust.Polyfill) (`Rust.Data/generated/`, NuGet
[Rust.Polyfills](https://www.nuget.org/packages/Rust.Polyfills)). It's an **official** source
for message layouts, so prefer it to decompilation. A small converter from those classes to
`.proto`, then `prost-build`, gives you typed Rust structs shared by the server and the bot.
Field numbers in `demo.rs` already match it (Entity.1 = BaseNetworkable, .3 = basePlayer, ...).

### 2.2 Prior art

- **Rust (game) headless clients:** no maintained open-source one turned up. Searches find
  only RakNet crates and server-side "fake player" plugins
  ([uMod thread](https://umod.org/community/rust/9084-stress-testing-a-server)). Expect to build
  it from scratch.
- **Rust+ companion protocol** is a *different* channel: WebSocket on `app.port`, protobuf
  `AppRequest`/`AppMessage` (`RustPlus.proto`) ([rustplus.js](https://github.com/liamcottle/rustplus.js),
  [RustPlusApi .NET](https://github.com/HandyS11/RustPlusApi), Python `rustplus` on PyPI). It
  doesn't help with joining the game, but the new server should implement it eventually (map
  markers, team chat, smart devices). The rustplus.js proto is a ready-made schema for it.
- **azalea** (local: `C:\Users\Hexay\azalea\azalea`, upstream
  [azalea-rs/azalea](https://github.com/azalea-rs/azalea)). Minecraft 26.1 bots in Rust-lang.
  Architecture: a workspace split by concern (`azalea-protocol` with derive-macro packet codecs
  and a fuzz target, `azalea-buf`, `azalea-auth`, `azalea-crypto`, `azalea-world`,
  `azalea-entity`, `azalea-physics`, `azalea-inventory`, `azalea-client`, top-level `azalea` with
  pathfinder and **swarm**). Everything runs as **bevy_ecs 0.18 plugins** (Bevy app/ecs/time/tasks
  only, no renderer). Graphics are explicitly a non-goal and live in a separate
  [azalea-graphics](https://github.com/urisinger/azalea-graphics). This is the template to copy:
  protocol crate → world/entity state crate → physics → ECS client → swarm, with a renderer bolted
  on later as an optional plugin.
- **mineflayer** (JS, [PrismarineJS/mineflayer](https://github.com/PrismarineJS/mineflayer)):
  shows that a separate, data-driven protocol package (`minecraft-protocol` + `minecraft-data`)
  outlives any one bot.
- **Graphical Rust-lang MC clients:** Stevenarella (inactive) → fork
  [Leafish](https://github.com/Lea-fish/Leafish) (multi-version) ([wiki.vg client list](https://wiki.vg/Client_List)).
  Lesson: a full graphical client is a much bigger project than a bot, and both stalled on
  rendering/UI breadth, not on the protocol.
- **SwarmBot** (Rust-lang MC swarm) and mc-bots (Java) are load-test-specific bots. Server-side
  "StressBots" plugins are the alternative they compete against.

### 2.3 Value for the server project (ranked)

1. **Protocol conformance / differential testing.** Golden traces come from three sources:
   - **Client demos (`.dem`)**: everything server→client, timestamped. `demo.rs` already parses
     the framing (§3).
   - **RustRelay**, an *official* server feature that streams the packets bound for one fake
     spectator to your HTTP/WebSocket endpoint (`relay.cfg_server_url`, `relay.cfg_fakeplayer`,
     `relay.cfg_filtermode`, ...; 12-byte `RRTS` session marker; AES-GCM/X25519 for console)
     ([RustRelay](https://wiki.facepunch.com/rust/RustRelay)). This is the cleanest ToS-safe way to
     capture vanilla server output with no bot at all. Point both vanilla and the new server at
     the same relay sink and diff the streams.
   - **Pcap** of a real client against your local vanilla server, needed for the client→server
     direction (Tick/RPC), which demos don't contain.
   Diff on a normalized form (entity set, prefabIDs, flag bits, positions within tolerance, RPC
   ids per tick), not on raw bytes. Network ids and timing will differ.
2. **Realistic load testing.** N real sockets exercise what server-side fake players skip:
   per-connection send queues, network-group subscription churn, encryption cost, snapshot
   serialization per observer, packet loss and RTT (add tc/clumsy-style impairment in the bot),
   and connection storms on wipe day. The bot should be a `tokio` multi-connection swarm
   (azalea-style) with scripted behaviours (idle, run in circles, build, raid, loot spam).
3. **Fuzzing.** Reuse the protocol crate for a cargo-fuzz target on the server's decoder (azalea
   ships `azalea-protocol/fuzz`).
4. **Demo replay as a load source.** Re-emit a recorded player's `EntityPosition` track as that
   bot's `Tick` inputs, so load uses human-shaped movement.

### 2.4 Recommended shape

- A `rust-proto` crate (prost types from Rust.Polyfill + framing + message enum), shared by the
  server, the bot and the demo tools. The server owns the encoder and the bot owns its usage. No
  copy of the schema anywhere else.
- A `rust-net` crate (transport trait; a RakNet impl first, Steam Networking optional).
- A `rust-bot` crate (ECS or plain tokio tasks; a swarm runner; behaviours; metrics export).
- Tag the enum ordering and the protocol string (`2634.289.1`) per game build. Rust updates
  monthly (forced wipe), so a `migrate` script like azalea's, regenerating from the newest
  Rust.Polyfill, is mandatory.
- Where Rust.Polyfill is silent (enum order, handshake order, encryption-per-type table), read
  the **Mono** server DLLs with ILSpy. They're managed, which is far easier than the IL2CPP
  client. Note the ToS §3.1.iii caveat. Interoperability exceptions exist in some jurisdictions,
  e.g. EU Software Directive Art. 6.

## 3. What `demo.rs` already decodes

`C:\Users\Hexay\rust-map-explorer\server-profiling\src\demo.rs` (311 lines):

- Framing: `"RUST DEMO FORMAT"` .NET string, `i32` header length + protobuf `DemoHeader`
  (version, level, seed, world_size, checksum, localclient), then `[i32 size][i64 timeMs][payload][0,0]`,
  ending at `size == -1`.
- Payload dispatch by `id - 140`. **Entities (5):** walks `ProtoBuf.Entity` and pulls
  `BaseNetworkable.uid` and `prefabID`; for 13 sub-messages (baseEntity, basePlayer, worldItem,
  buildingBlock, codeLock, storageBox, ...) it records **only that they're present**.
  **EntityDestroy (6):** counted. **RPCMessage (9):** target uid. **EntityPosition (10):**
  uid + pos (rotation skipped).
- **Not decoded:** any sub-message body (BaseEntity pos/flags, BasePlayer inventory/model state),
  Effect, ConsoleMessage, GroupDestroy, EntityFlags, RPC payloads, and the client→server direction.
  It's a hand-rolled varint walker. Swapping in prost types from §2.4 gives full decoding for
  almost no extra code, and the same crate then serves the server.

## 4. Full graphical client

### 4.1 What you'd be replacing

The Unity 6.3 IL2CPP client: 300 MB of native game code, 51 GB of bundles, D3D11/12, HDRP-like
custom pipeline (`Rust.RenderPipeline.dll`), Burst jobs, BurstCloth, DLSS/Reflex plugins, Rust UI
Toolkit plus Flexbox UI, a skeleton/animation system (`Facepunch.Skeleton.dll`), FMOD-or-Unity
audio, voice, and EAC. IL2CPP means **no readable client logic**. Client-side prediction,
animation state machines and shader behaviour would have to be reconstructed by observation.

### 4.2 Work breakdown (order-of-magnitude)

| Subsystem | Notes | Size |
|---|---|---|
| Asset loading | UnityFS → SerializedFile → TypeTree → Mesh/Texture2D/Material/Prefab hierarchy. **Mostly exists** in `rustmap-assets` | small (have it) |
| Terrain | Heightmap/splat/topology from the map + procedural worldgen. User has `rustmap-format` + `worldgen` | small–medium |
| Static prefabs + LOD + culling | Existing WebGL viewer does monuments, interiors, detail streaming (`viewer/web/src/render3d`, ~3.8k TS lines) | medium (port to wgpu) |
| Shaders/materials | Rust's custom shaders (terrain blending, foliage wind, water, sky, fog, decals). Can't reuse Unity shader binaries, so rewrite in WGSL by eye | **large** |
| Skinned meshes + animation | Player/NPC/animal skeletons, AnimationClip decode, blend trees, IK, viewmodels per weapon | **very large** |
| Client prediction | Movement/collision locally (needs colliders, which `collidertri` bin hints at), reconciliation with server snapshots | large |
| Items/building/UI | Inventory, crafting, building plan previews, hotbar, map, chat, F1 console, menus | **very large** |
| Effects/audio | Effect prefab playback, particles, positional audio (AudioClip decode, FSB/Vorbis) | large |
| Voice | Opus voice over `VoiceData` | small–medium |

Realistic scope: the bot is a 1–2 month project. A "spectator / debug-viewer" client (terrain,
prefabs, entities as boxes or static meshes, free camera, no input) costs 2–4 months, given that
`rustmap-assets` and the viewer exist. A playable client is a **multi-year, multi-person** effort,
comparable to OpenMW (15+ years) and
[Veloren](https://veloren.net) (a custom wgpu renderer, but with its own simpler voxel assets).

### 4.3 Existing local building blocks

- `C:\Users\Hexay\rust-map-explorer\viewer\crates\rustmap-assets` (39 files, ~6k lines): UnityFS,
  serialized files, typetree, objects, mesh/vertex, material, texture + BC1, prefab hierarchy and
  transforms, string pool, manifest, loot/spawn tables, bake bins (`extract`, `bake`, `texbake`,
  `interiors`, `scenes`, `collidertri`, `terraintex`). No skinning/animation/audio modules by
  name, so those are the main gaps.
- `viewer/crates/rustmap-format` (map protobuf, LZ4, height/splat/shade), `rustmap-wasm`,
  `rustmap-spawn`.
- `viewer/web` is a **TypeScript WebGL** renderer (terrain, water, prefab batching, quadtree,
  frustum, interior/detail streaming), not wgpu/bevy. A native client would port these to wgpu
  (or Bevy, which reuses azalea's ECS choice) and keep `rustmap-assets` as the loader.
- Third-party Rust-lang Unity readers to compare against or borrow from:
  [io_unity](https://lib.rs/crates/io_unity),
  [unity-asset-binary/decode](https://docs.rs/unity-asset-binary),
  [rabex](https://docs.rs/rabex).

### 4.4 Assets and anti-cheat for a graphical client

- **Load from the user's install at runtime** (path discovery via Steam library folders), with an
  optional local cache. Ship no derived meshes or textures. That is the OpenMW ("you need to own
  and install the original game") and OpenRA ("these files are not covered by the OpenRA license")
  model ([OpenMW](https://openmw.org), [OpenRA](https://www.openra.net)).
- **EAC:** a custom client has no EAC, by design, and can only join servers running
  `server.eac 0`. That is exactly your own server. Make the new server **refuse** custom clients
  unless it's in dev/insecure mode, so the client can't be pointed at anything else by accident.
  Also never let the custom client open the official server list (it ships
  `client.serverlist.1.db`, so don't read it).
- Don't inject into or hook the IL2CPP client. Even on your own server, that's the textbook
  cheat-detection pattern and achieves nothing a protocol bot can't.

## 5. Recommendation

1. Build the **headless bot** first. It costs little and pays off fast: shared prost schema from
   Rust.Polyfill, a ruknet fork for transport, a `dev_auth` mode on the new server, and a swarm
   runner modelled on azalea.
2. Use **RustRelay + demos** for vanilla golden traces (no bot against vanilla). Upgrade `demo.rs`
   to prost types and write a normalized stream differ.
3. A **spectator client** (wgpu or Bevy + `rustmap-assets`) is a reasonable later milestone for
   visual debugging of the new server.
4. Treat a **playable client** as out of scope unless it becomes the main project. Skinned
   animation, shaders and UI dominate the cost, and none of it can be read out of the IL2CPP
   binary.
