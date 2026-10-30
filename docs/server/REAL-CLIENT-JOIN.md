# Real client joins rsf-server (M1 step 4, manual)

The user's game client was build 25902425 at M1 (network protocol 2634, the same as staging
25675327; the only schema difference is LivestockAnimal field 30, which M1 never sends). Since
2026-10-24 it is 26140533 (protocol 2635, changeset 168909 = staging 26139947): run the server on
its defaults with the `out/m2-26139947` world. rsf-server's default `steam` auth validates the
client's ticket like vanilla (Steam running on this machine; docs/server/SERVER.md § Connection
lifecycle). `+rsf.auth dev` trusts the SteamID instead: keep that on loopback.

## 1. Start our server

```
cargo run -p rsf-server -- +rsf.map out/maps/proceduralmap.1000.12345.289.map ^
  +server.ip 127.0.0.1 +server.port 28015 +rsf.capture out/capdiff/realclient.jsonl
```

(`task server -- +server.ip 127.0.0.1 +rsf.capture out/capdiff/realclient.jsonl +rsf.auth steam`
is the same; `task server` alone uses dev auth.) No RustDedicated may be bound to UDP 28015. The
log must show `auth: steam (…)`, later `SteamServer Connected`, and:

```
map out/maps/proceduralmap.1000.12345.289.map: size 1000 seed 12345 checksum 7e32b716… (… prefabs, … paths)
listening on 127.0.0.1:28015
answering Steam A2S_INFO queries on 127.0.0.1:28015
```

Defaults are vanilla's: `server.leveltransfer true` (the client asks for the map's prefabs and
paths), encryption 0, A2S on the game port (`server.queryport 0`). Switches for the fallbacks
below: `+server.leveltransfer false`, `+rsf.query false`, `+server.queryport 28016`.

## 2. Connect the client

1. Start Rust from Steam (it launches `RustClient.exe` through the `Rust.exe` EAC wrapper), or
   start `RustClient.exe` directly: Facepunch's documented EAC-disabled mode, which joins only
   non-EAC servers such as ours (the RenderDoc path, docs/client/FIDELITY.md § Vanilla client under
   RenderDoc). Our Approved says encryption 0 and the server never speaks EAC.
2. Main menu, press **F1**, type `client.connect 127.0.0.1:28015`, Enter.
3. The client generates map 1000/12345 itself (no `levelUrl`); the first time this takes minutes.

## 3. What the server log shows, phase by phase

Every line carries the connection id (`ConnId(n)`) and `join:`.

| Phase | Log line | If it stops here |
|---|---|---|
| RakNet up | `join: transport connected from 127.0.0.1:<port> — RequestUserInformation` | transport: client never got our reply 2 / connection request accepted |
| user info | `join: GiveUserInformation — "<name>" steamid <id> protocol 2634 os "windows" changeset <n>` | a kick line follows with the reason (protocol, empty token …) |
| Steam ticket | `Steam ValidateAuthTicketResponse <id> (owner <id>): Ok(())` | "Steam Auth …" kick: the `Rejecting connection -` line has the reason |
| auth + Approved | `join: auth ok — Approved sent (level "Procedural Map", seed 12345, size 1000, checksum …, transfer true)` | client rejected Approved: look at its F1 console / `output_log` |
| world transfer | `join: World requested — <n> packets` | (only with leveltransfer) |
| Ready + spawn | `join: Ready — <name> with steamid <id> spawned as NetworkId <id> at Vec3 …, StartLoading sent` | client stuck in world generation / loading screen |
| EnterGame | `join: EnterGame — FinishLoading sent, player <id> has spawned` | snapshot queue never drained |
| client RPCs | `RPC UpdateSteamInventory … ignored in M1 (noted once)` and similar, once each | none expected to kick; a kick says "Invalid Packet: RPC Message" |
| awake | `join: woke up (EndSleeping)` | see below |
| leave | `ConnId(n) disconnecting: Disconnected` then `disconnected: Disconnected` | |

Since 2026-10-18 the join is vanilla's **new-player** path (docs/server/SERVER.md "Join order"):
the client briefly gets a dead player in Limbo, then the respawned one, a second loading pass,
and faces the spawn's random direction (ForceViewAnglesTo) instead of +z. It then spawns
**asleep, exactly as vanilla's fresh respawn does** (vanilla 25675327: player flags 272 =
Connected|Sleeping until a JUMP tick). In the vanilla real-client capture that JUMP came 0.94 s
after the first tick. If you did not press anything on vanilla, the client wakes itself and
should do the same here (log `woke up` without a key press — please report which); if you did,
press Space or click, as on vanilla. While moving, your own position echo now arrives per
moving tick (~22/s on vanilla) rather than at most 16/s.

`RUST_LOG=debug` adds more; the capture file records every packet both ways, and
`cargo run -p capdiff -- out/tap/25675327-realclient/tap.jsonl out/capdiff/realclient.jsonl --vanilla last`
diffs it against the real client's vanilla join (docs/net/CAPDIFF.md); capcheck it with
`cargo run -p rsf-net --bin capcheck -- out/capdiff/realclient.jsonl` (expect 100 % exact).

## 4. Known risks and what to try

- **Server-browser query / transport choice.** The client may query the server (Steam A2S) before
  connecting and pick its transport from the `pt` gametag (research/10-transport.md §6). We answer
  A2S_INFO with `ptrak` in the keywords on the game port, like vanilla's `queryport 0`
  (ServerMgr.cs:1835). If the log shows no `transport connected` line at all, retry with
  `+server.queryport 28016` (the client then cannot find it by game port, which tells us whether
  the query matters) and report.
- **World transfer.** If the client hangs after `World requested`, retry with
  `+server.leveltransfer false` (client generates everything from seed/size).
- **Checksum.** Our `World.Checksum` port has never been compared with a vanilla value for this
  map; the client does not overwrite a server-sent checksum (WorldSetup.cs:241-244, 410-413), so a
  mismatch is not expected to reject the join.
- **Not sent yet** (allow-listed in data/capdiff-allow.toml): default items (rock/torch),
  ReceiveCargoPatrolPath, metabolism/modifier updates, OnModelState broadcasts, world entities,
  Client_ReceiveTrees.
  The client may show an empty belt and no monuments' NPCs; that is expected.

Report the last `join:` line reached and, if the client disconnected, its F1 console message.
