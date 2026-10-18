# Real client joins rsf-server (M1 step 4, manual)

The user's game client is build 25902425 (network protocol 2634, the same as staging 25675327;
the only schema difference is LivestockAnimal field 30, which M1 never sends). rsf-server runs
`dev` auth: it trusts the SteamID and never checks the ticket. **Keep it on loopback.**

## 1. Start our server

```
cargo run -p rsf-server -- +rsf.map out/maps/proceduralmap.1000.12345.289.map ^
  +server.ip 127.0.0.1 +server.port 28015 +rsf.capture out/capdiff/realclient.jsonl
```

(`task server -- +server.ip 127.0.0.1 +rsf.capture out/capdiff/realclient.jsonl` is the same.)
No RustDedicated may be bound to UDP 28015. The log must show:

```
map out/maps/proceduralmap.1000.12345.289.map: size 1000 seed 12345 checksum 7e32b716… (… prefabs, … paths)
listening on 127.0.0.1:28015
answering Steam A2S_INFO queries on 127.0.0.1:28015
```

Defaults are vanilla's: `server.leveltransfer true` (the client asks for the map's prefabs and
paths), encryption 0, A2S on the game port (`server.queryport 0`). Switches for the fallbacks
below: `+server.leveltransfer false`, `+rsf.query false`, `+server.queryport 28016`.

## 2. Connect the client

1. Start Rust from Steam (it launches `RustClient.exe`). Easy Anti-Cheat is irrelevant here:
   our Approved says encryption 0 and the server never speaks EAC; if the launcher insists on
   EAC, connect anyway — an insecure server does not require it.
2. Main menu, press **F1**, type `client.connect 127.0.0.1:28015`, Enter.
3. The client generates map 1000/12345 itself (no `levelUrl`); the first time this takes minutes.

## 3. What the server log shows, phase by phase

Every line carries the connection id (`ConnId(n)`) and `join:`.

| Phase | Log line | If it stops here |
|---|---|---|
| RakNet up | `join: transport connected from 127.0.0.1:<port> — RequestUserInformation` | transport: client never got our reply 2 / connection request accepted |
| user info | `join: GiveUserInformation — "<name>" steamid <id> protocol 2634 os "windows" changeset <n>` | a kick line follows with the reason (protocol, empty token …) |
| auth + Approved | `join: auth ok — Approved sent (level "Procedural Map", seed 12345, size 1000, checksum …, transfer true)` | client rejected Approved: look at its F1 console / `output_log` |
| world transfer | `join: World requested — <n> packets` | (only with leveltransfer) |
| Ready + spawn | `join: Ready — <name> with steamid <id> spawned as NetworkId <id> at Vec3 …, StartLoading sent` | client stuck in world generation / loading screen |
| EnterGame | `join: EnterGame — FinishLoading sent, player <id> has spawned` | snapshot queue never drained |
| awake | `join: woke up (EndSleeping)` | the client spawns asleep: click or press Space |
| leave | `ConnId(n) disconnecting: Disconnected` then `disconnected: Disconnected` | |

`RUST_LOG=debug` adds more; the capture file records every packet both ways, and
`cargo run -p capdiff -- out/tap/25675327/tap.jsonl out/capdiff/realclient.jsonl --vanilla last`
diffs it against the vanilla join (docs/net/CAPDIFF.md).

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
  ReceiveCargoPatrolPath, metabolism/modifier updates, OnModelState broadcasts, world entities.
  The client may show an empty belt and no monuments' NPCs; that is expected.

Report the last `join:` line reached and, if the client disconnected, its F1 console message.
