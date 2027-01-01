# tap + capcheck — real-traffic check of the game message codecs

Three pieces:

| Piece | Path | Role |
|---|---|---|
| Message codecs | `crates/rsf-net/` | `MessageType`, `NetReader`/`NetWriter`, one typed codec per message, `Packet` dispatch, `TickStream` |
| Tap mod + runner | `tools/tap/`, `tools/tap-run.sh` | Harmony mod recording every packet a vanilla server sends/receives, pre-encryption |
| capcheck | `crates/rsf-net/src/bin/capcheck.rs` | decode → re-encode every captured packet, byte-compare, per-type table |

```
[SERVER_DIR=<install>] [CAPTURE_SECONDS=120] [MAX_MB=256] [RELAY=1] [LOOPBACK_AUTH=1] [OWNERS=<ids>] \
    [PORT=28945] [STOP_FILE=<path>] tools/tap-run.sh          # all options: its header
cargo run -p rsf-net --bin capcheck -- out/tap/<build>/tap.jsonl
```

## rsf-net rules

Spec: research/08-protocol-handshake.md; every codec cites its decompile line (build 25902425,
same layouts in staging 25675327).

- Packet = `Message.Type + 140` then the payload. `Payload::encode` returns the whole packet.
- Primitives are raw little-endian; `Bool` reads any nonzero byte as true (the one lossy primitive).
- `String`: u32 length + UTF-8. Kept raw on decode; `sanitize(s, max, multiline)` reproduces
  `NetRead.StringInternal` (cut to `max` UTF-16 units, control chars → space) for handlers.
- Strict decode errors where the game throws (`EndOfPacket`), or would return empty/null **without
  consuming the body** and desync the rest (`StringRaw`/`BytesWithSize` over their max, any length
  over the remaining bytes). Also stricter than the game: trailing bytes (`TrailingBytes`) and invalid
  UTF-8 (`InvalidUtf8`; the game decodes it lossily).
- Handler rejections that precede game state are `Rejected(reason)`: GiveUserInformation magic ≠ 228,
  empty os/username/token; client console command over 100000 bytes.
- Protobuf last: `NetReader::proto` and `NetWriter::finish_proto` consume the reader/writer. A proto
  tail stops at end or a 0x00 key; bytes after the 0x00 are `TrailingBytes`.
- Proto limits: server→client protos decode with `Limits::NONE`; `Ready` with `Limits::rpc()` + a
  512-element repeated budget; `Tick` with `Limits::rpc()`.
- Direction matters for `World` (C→S `i32` request / S→C `WorldMessage`), `ConsoleCommand` (C→S
  `StringRaw(100000)` / S→C `String`), `VoiceData` (C→S blob / S→C `u64` + blob). A type with no
  layout in a direction is `Unhandled` (the server kicks "Sent Unhandled Message").
- `Tick` is stateful: `TickStream` keeps the per-connection baseline, starting at `new PlayerTick()`.
  A session's first tick has no previous one: `WriteToStreamDelta(null)` is a full `Serialize`
  (PlayerTick.cs:170-180; no guideValid/activeItem/parentID), which capcheck re-encodes so. Gotcha:
  ticks recorded from rsf-client before 2026-10-18 delta-encoded the first one against a NaN
  baseline, so out/tap/25675327 has 2 non-exact first ticks (165/167).
- RPC arguments and sync-var values stay opaque bytes after the header.
- capcheck's `drift` column: a Tick whose re-encoding differs but decodes to the same tick. The
  client deltas against its own last-sent tick; a Vector3 field moving by less than Unity's `!=`
  epsilon is skipped while the client keeps the new value, so a later tick resends a component the
  server already holds (`ModelState.guideRotation.x`, 2026-10-24 corpus: 1 + 2 Ticks). Not
  reproducible from the server-side baseline; drift does not fail the run.

## Tap (`tools/tap/`)

Inert unless `RSF_TAP=1`. Patch points (build 25902425 `Facepunch.Raknet/Facepunch.Network.Raknet/Server.cs`,
same in staging):

- **Send:** prefix on `Server.ProcessWrite(NetWrite)` (:282). Both `NetWrite.Send` (direct or via the
  write thread) and `SendImmediate` end here, before `Encrypt`, which copies (`EncryptCopy`,
  `Facepunch.Network/Network/BaseNetwork.cs:559-595`), so the buffer is plaintext at any level.
- **Receive:** prefix on `Server.ProcessRead(NetRead)` (:200), called after `Decrypt`
  (`BaseNetwork.cs:224-245`) and before `ServerMgr.OnNetworkMessage` (`Assembly-CSharp/ServerMgr.cs:110`).
  Ids below 140 (RakNet's own) are skipped.
- Every patch body is wrapped; failures are logged (first 5) and never reach game code.

Output `HarmonyMods/rsf-tap/tap.jsonl`, one line per packet:
`{"t":<unix s>,"conn":<guid>,"dir":"out"|"in","type":"Entities","len":N,"to":<recipients>,"fake":true?,"raw":"<hex>"}`.
A multi-recipient write is one line (`conn` = first recipient). An `in` line read on the main
thread (always: `Net.sv.Cycle` calls `ProcessRead` there) adds `"f":<Time.frameCount>,
"tt":<Time.time bits>`, the frame that handled it (replay groups by it: docs/net/replay/SESSIONS.md § Several
sessions (One step per vanilla frame)). An `out` line queued on the main thread (captures since
fix-tapframes) adds `"sf":<Time.frameCount>,"stt":<Time.time bits>`, the frame whose `NetWrite.Send` /
`SendImmediate` queued it (prefixes keyed by the pooled NetWrite; its `t` is the write thread's
`ProcessWrite`, often a frame or more later); `rsf_net::tap::SendFrame`, the puppet pins' `tt`
(`animal/puppet.rs::due`). Writing stops at `RSF_TAP_MAX_MB`
(default 256; `done.json.dropped` counts the rest). After `RSF_TAP_SECONDS` (default 120) from server
start it closes the file and writes `done.json` (per-type counts). Gotcha: `Message.Type.Last` aliases
28, so the type name is special-cased to `PackedSyncVar`.

Random draws (`RandTap.cs`, `rand.jsonl`), the clock taps that share that file (aim, world,
save, frame, subscription, body clocks) and `CarShapesTap.cs`: docs/net/TAP-CLOCKS.md.
Clock records have no `s1` and are not draws.

A towing horse's joint per fixed step (`TowJointTap.cs`, `RSF_TAP_TOW=1`, towjoint.txt): both bodies and PhysX's data words.

Named bodies per fixed step (`BodyStepTap.cs`, `RSF_TAP_BODYSTEPS=<net id or type name,…>`, bodysteps.jsonl): settings, colliders,
shapes and nearby statics at the first `FixedUpdate`, then the transform and `Sc::BodyCore` at each and the step's
contact points. `RSF_TAP_BODYSTEPS_ALL=1` adds every awake body and contact pair per step, `RSF_TAP_BODYSTEPS_SHAPES=1` the shapes at each,
`RSF_TAP_BODYSTEPS_NEAR=<m>` the radius for the colliders around it (1).
A vehicle's first steps from ServerInit on (`VehicleStepTap.cs`, `RSF_TAP_VEHICLESTEPS=<short name>`, vehiclesteps.txt): script
calls, Unity's PhysX writes between them, shapes, hulls, wheels, joints.

Group order (`GroupOrderTap.cs`, rand.jsonl): as `SaveRestore.Save` starts and at an `rsf.mark start…` (before
the mark line), one `{"t","tt","clock":"group_order","group":<id>,"ids":[net ids],"members":[[prefab id, world
position x, y, z as f32 bits] per id]}` per network group with members, `ids` in `Group.networkables` (ListHashSet)
slot order: join/swap-remove history a live `.sav` does not keep. The replay pins the last dump at or before the
window start (`clock_ticks.group_order`, `group_members`) and ours reorders its groups to it as the window opens
(`entity::group_pins::seed_order`). A recorded id ours lacks takes ours' unrecorded aside-id member (a live save's
boot children: map and crate markers, `children::restored`) of the same prefab and position bits, one-to-one only;
other recorded ids ours lacks are skipped, ours' unrecorded members follow (counts, matched and unmatched, in the
`group order pin:` log line; captures before `members` match nothing). No connection is
subscribed at a capture's start, so there is no per-connection `SnapshotQueue` state to record.

Function probes (`Probe*.cs`; on with `RSF_PROBES=<probes.toml>`, `tools/tap-run.sh PROBES=`,
`botfarm --probes`): the fns in `data/probes.toml` get a prefix (args + watch paths, pre-call) and
finalizer (ret) and write `HarmonyMods/rsf-tap/probe.jsonl`; botfarm slices it per scenario.
`probe-done.json` (records, dropped, bytes, ms) is refreshed every second. Config and record
format: docs/net/PROBES.md. Cost (botfarm bigmap siege, 1 bot, seeded config, 11 overloads):
129 records, 6.0 ms total (~47 µs/record, mostly reflection on first use).

### Handler coverage (`CoverageHooks.cs`, `CoverageLog.cs`; off with `RSF_TAP_COVERAGE=0`)

`HarmonyMods/rsf-tap/coverage.jsonl`, one line per client RPC / console command the server
handled, format in docs/design/BOTFARM.md § coverage.jsonl. `coverage-done.json` (`lines`,
`rejects`, `guard_tests`) is refreshed every second. A message is open from its handler's prefix
to its finalizer (main thread only); guard, kick and AntiHack hooks inside that window set its
first `reject`. Hook points (build 26139947), each chosen as the narrowest method every message
of its kind passes through once:

- **RPC:** prefix/finalizer on `ServerMgr.OnRPCMessage` (private) — every RPCMessage, including
  ones for a missing entity (`no-entity`), which never reach `BaseEntity.SV_RPCMessage`. Entity id
  and name id are read from the packet buffer (bytes 1..13), not via `NetRead`, so the read
  position is untouched.
- **Handled:** prefix on `Analytics.Azure.ShouldLogRPC` and `OnServerRPC`. `SV_RPCMessage` calls one
  of them exactly when an `OnRpcMessage` override (entity or component) returned true; neither →
  `unhandled` (id not handled by that entity, invalid or stalled player). Patching the
  ~hundreds of `OnRpcMessage` overrides instead would cost a hook per base call per RPC.
- **Guards:** prefix/postfix on every static `Test` of the `BaseEntity.RPC_Server.Conditional`
  subclasses (12 methods: MaxDistance, IsVisible(TwoWay), FromOwner, IsActiveItem, FromMounted,
  FromOwnerOrMounted, CallsPerSecond, InputValidation overloads). Generated `OnRpcMessage` code
  calls them before the handler and returns on false; a depth counter keeps only the outermost
  (FromOwnerOrMounted calls FromOwner/FromMounted).
- **Console:** prefix/finalizer on `ConsoleNetwork.OnClientCommand`, postfix on
  `ConsoleSystem.RunWithResult` (its last call inside the window is the client's command; nested
  runs finish first). Gotcha: an unknown command comes back as `PermissionDenied` with no
  `Command`; the postfix re-resolves the name (`new ConsoleSystem.Arg`, failure path only) to
  report `CommandNotFound`.
- **Kicks:** prefix on `Facepunch.Network.Raknet.Server.Kick` — every kick (auth rejects, packet
  floods, `BasePlayer.Kick`, `RPC Error in …`). **AntiHack:** prefixes on `AntiHack.Log` and
  `AntiHack.AddViolation` (`<type> violation`, or `<type> rejection` at amount 0 — NoClip and
  SpeedHack under the default penalties). Outside an open message they get `kick`/`antihack` lines.

Cost: a static-field check per hook outside messages; per handled message one dictionary lookup
(entity), one `StringPool` lookup and one ~200-byte line. Not covered: a handler's own early
returns inside the RPC body (`ok` stays true) and Tick/voice/other message types.

### Loopback auth (`LoopbackAuth.cs`) and `rsf.*` commands (`Commands.cs`)

`rsf.loopbackauth` (server convar, default 0; `+rsf.loopbackauth 1` works on the command line):
a prefix on `Auth_Steam.Run` (an iterator) returns an empty enumerator for a connection whose
`IPAddressWithoutPort()` is `127.0.0.1`, after setting `authStatusSteam = "ok"` and `ownerid =
userid` — what `Auth_Steam.ValidateConnecting` sets for `AuthResponse.OK`. `BeginPlayerSession` is
never called. Every other address goes through vanilla's auth. EAC needs no patch: with
`server.encryption 0` the server is insecure (`ServerMgr.OpenConnection`), and `EACServer.OnJoinGame`
then approves locally. The token checks before it still apply: `GiveUserInformation` needs 1..512
bytes, `ConnectionAuth.OnNewConnection` ≥ 32 (rsf-client's DevAuth sends 32 zero bytes).

`rsf.mark <label>` (admin) appends `{"t","kind":"mark","label"}` to tap.jsonl (flushed at once,
not subject to `RSF_TAP_MAX_MB`) and replies with its `t`. capcheck and capdiff (hence replay)
read lines through `rsf_net::tap::parse_line` and skip non-packet records. Commands are added to
`ConsoleSystem.Index.Server.Dict` in a postfix of `ConsoleSystem.Index.Initialize`, because mods
load before `Bootstrap.Init_Tier0` rebuilds the index.

Runner `tools/tap-run.sh` (truth-run pattern): staging default, identity `rsf-tap`, ports
28945/28946/28947, `+server.encryption 0 +server.seed 1 +server.worldsize 1000`; refuses if a server
from that exe runs; clears the previous capture; builds per install into `out/tap-bin/<build>/`;
always undeploys the DLL, `HarmonyMods/rsf-tap` and `server/rsf-tap` on exit; copies
`tap.jsonl`, `rand.jsonl`, `coverage.jsonl`, `done.json`, `relay-status.txt`, `server.log` to
`out/tap/<build>/` (gitignored). Botfarm options: `LOOPBACK_AUTH=1` (`+rsf.loopbackauth 1
+server.maxconnectionsperip 64`; vanilla allows 5 per IP), `OWNERS`/`MODERATORS=<steamids>`
(users.cfg `ownerid`/`moderatorid`), `PORT` (rcon +1, query +2), `STOP_FILE`.

Two loopback-auth clients with distinct ids overlap; one reusing a connected id is kicked "You are
already connected as a player!".

### Deterministic mode (`DetMode.cs`, `RSF_DETERMINISM=<seed>`; spike)

Vanilla on a frame clock: `tools/determinism-run.sh` (env flags, outputs `det.jsonl`,
`det-end.sav`, optional `det-rand.jsonl` draw census, `det-invokes.txt`, `det-invokereg.txt`;
`RSF_DET_INPUT=record|replay:<det-input.bin>` frame-locks client input). Ours' side:
`+rsf.lockstep 0.03125` (`+rsf.detfill <det run>`: census draws — a Gen1 brain part's draw
carries its NPC as `ent` since 2026-11-18, and ours' brains take only their own NPC's
(`rand::shared::with_owner`) — det-invokes.txt's in-frame
invoke order, det.jsonl's start `todfrac` = `TOD_Time.timeFraction`; `+rsf.detinput <det-input.bin>`) and
`replay randdiff <det run dir> <ours randlog>`; the input path given to the tap must be
absolute (the server runs from its install). What it changes, what still differs and the
numbers: research/determinism-spike.md § Stage 3. Boot and frame cost, the navmesh cache
(`<save>.navmesh` + `.key`, written by the first det boot of a build/.sav/.map, `NAVCACHE=0` to
build) and the parallel synchronous tile builds (`DetNavDefer.cs`): § Cost there.
Clocks (`DetClock.cs`): `DateTime.Now/UtcNow` and `DateTimeOffset.Now/UtcNow` read 2026-01-01T01:00Z +
frames·dt (ours: `LOCKSTEP_EPOCH`); `Time.frameCount` reads `(1<<24)` + frames since start; seeded
`new System.Random()`/`Guid.NewGuid()` counters reset at start and log to `det-ids.jsonl`
(`{f, kind, n, caller}`). `RSF_DET_ENDSAVE=boundary`: the end save at the start of frame N+1, where ours'
lockstep saves (det scenarios use it). The start line's `navbuilding`: Unity navmeshes still building.
Det scenarios as regress entries: docs/net/replay/DET.md.

## Traffic without a client: RustRelay fake spectator

RustRelay (wiki.facepunch.com/rust/RustRelay; `Facepunch.Network/Network.Relay/RustRelay.cs`) streams
Entities/EntityDestroy/EntityPosition/Effect/EntityFlags (+ RPC, console, voice by config) to a
self-hosted endpoint (`/ws/ingest` WebSocket, `/api/*` uploads). With `FakePlayer`,
`RustRelayFakePlayer` (`Assembly-CSharp/RustRelayFakePlayer.cs`) spawns an invisible dead player with
a fake `Connection` (guid 18446744072328424364) subscribed to every group, and ticks
`SendEntityUpdates` for it each frame. Its packets go through the normal send path; the transport
skips the fake connection (`Raknet/Server.cs:292`) but `ProcessWrite` still sees them — so **the tap
captures a real spectator's server→client stream with no relay server and no client**.

How `-Relay $true` (default) enables it:

1. Writes `server/rsf-tap/cfg/relay_cfg.json` (`Enabled`, `FakePlayer`; no URL/token; console and
   voice off), loaded by `relay.cfg_reload` at `Bootstrap.cs:212`. With no URL/token
   `RustRelay.AttemptRestart` never runs (`ServerMgr.cs:666`), nothing is uploaded.
2. `RSF_TAP_RELAY=1`: the mod skips `RustRelay.EnqueuePacket`. Without that the relay send thread
   fails to connect, fails over, sets `Enabled=false` and the fake player is shut down.
3. Gotcha: the fake player is first created in `ServerMgr.Initialize` (:665) before `Net.sv` is
   connected, so its GroupEnter packets are dropped (`OnEnterVisibility` checks `IsConnected`,
   :1918-1927). At server start the mod re-creates it (`Shutdown` + `SyncWithConfig`), replaying the
   join on the live server.

Capturing the relay's own WebSocket stream would need a local `/ws/ingest` + `/api/*` sink; not built,
because the tap already records the same NetWrite buffers (the relay sends `GetBuffer()` verbatim
when unencrypted, `RustRelay.cs:1020-1028`) plus GroupEnter/GroupChange/PackedSyncVar it does not relay.

## Results (2026-10-17, staging 25675327, seed 1, size 1000, 120 s)

| dir | type | packets | byte-exact |
|---|---|---|---|
| out | Entities | 14881 | 14881 |
| out | EntityPosition | 28870 | 28870 |
| out | GroupChange | 362 | 362 |
| out | EntityFlags | 197 | 197 |
| out | RPCMessage | 197 | 197 |
| out | PackedSyncVar | 133 | 133 |
| out | Effect | 9 | 9 |
| out | EntityDestroy | 3 | 3 |
| out | ConsoleReplicatedVars | 2 | 2 |
| out | GroupEnter | 1 | 1 |
| | **all** | **44655** | **44655** (0 mismatched, 0 undecodable) |

44628 of the packets are addressed to the fake connection; the rest are broadcasts with no recipients.
10.3 MB of JSONL. An earlier run without the re-creation had no GroupEnter at all (48437/48437 exact).

Real client (2026-10-18): out/tap/25675327-realclient (RustClient.exe 25902425 on staging) —
capcheck 79428/79428 byte-exact, incl. 2193 Ticks and 75 client RPCs; the same client on
rsf-server (out/capdiff/realclient.jsonl) 11703/11703.

## Not covered yet

- QueueUpdate and S→C WorldData from vanilla (the real client used the map-cache URL).
- Only one GroupEnter is sent to the fake spectator although it subscribes to every group
  [unexplained; the subscriber's other groups may be entered without the callback].
- RPC argument layouts and sync-var value types are not decoded (opaque bytes).
- capdiff (vanilla vs ours) and rsf-server's `+rsf.capture`: docs/net/CAPDIFF.md. The record
  format lives in `rsf_net::tap` (shared by capcheck, capdiff and the server).
