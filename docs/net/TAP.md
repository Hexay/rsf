# tap + capcheck — real-traffic check of the game message codecs

Step 3a of the parity tooling (research/11-parity-tooling.md §6). Three pieces:

| Piece | Path | Role |
|---|---|---|
| Message codecs | `crates/rsf-net/` | `MessageType`, `NetReader`/`NetWriter`, one typed codec per message, `Packet` dispatch, `TickStream` |
| Tap mod + runner | `tools/tap/`, `tools/tap-run.ps1` | Harmony mod recording every packet a vanilla server sends/receives, pre-encryption |
| capcheck | `crates/rsf-net/src/bin/capcheck/` | decode → re-encode every captured packet, byte-compare, per-type table |

```
pwsh -File tools/tap-run.ps1 [-ServerDir <install>] [-CaptureSeconds 120] [-MaxMB 256] [-Relay $true]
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
A multi-recipient write is one line (`conn` = first recipient). Writing stops at `RSF_TAP_MAX_MB`
(default 256; `done.json.dropped` counts the rest). After `RSF_TAP_SECONDS` (default 120) from server
start it closes the file and writes `done.json` (per-type counts). Gotcha: `Message.Type.Last` aliases
28, so the type name is special-cased to `PackedSyncVar`.

Random draws (`RandTap.cs`; off with `RSF_TAP_RAND=0`): `UnityEngine.Random`'s draws are
InternalCalls Harmony can't patch, so a prefix/finalizer on a curated list of vanilla methods (the
sites rsf-server ports, `RandTap.Sites`; missing ones are logged) reads `Random.state` around each
main-thread call and writes `HarmonyMods/rsf-tap/rand.jsonl` beside `tap.jsonl` (the packet format
is untouched): `{"t":<unix s>,"site":"Type.Method","depth":<open recorded calls>,"s0":[4 u32],
"s1":[4 u32]}` per call that drew. At server start one `{"t",…,"cal":[{"op","v":[f32 bits],"s"}]}`
line holds seeded outputs of every Random API (state saved and restored), the test vectors for
`rsf_server::rand::unity`. `rand-done.json`: calls, records, ms spent. Replay: docs/net/REPLAY.md
§ Pins `draws`. Cost (staging 26139947, M2 save, relay, boot + 120 s): 1,768 calls, 1,484 records,
9.6 ms total.

Runner `tools/tap-run.ps1` (truth-run pattern): staging default, identity `rsf-tap`, ports
28945/28946/28947, `+server.encryption 0 +server.seed 1 +server.worldsize 1000`; refuses if a server
from that exe runs; clears the previous capture; builds per install into `out/tap-bin/<build>/`;
always undeploys the DLL, `HarmonyMods/rsf-tap` and `server/rsf-tap` in `finally`; copies
`tap.jsonl`, `rand.jsonl`, `done.json`, `relay-status.txt`, `server.log` to `out/tap/<build>/`
(gitignored).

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
