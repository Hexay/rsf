# Botfarm — generated vanilla sessions, replayed against rsf-server

Hand-recorded corpus sessions cover only what a person did. The botfarm generates sessions
instead: headless bots play on a **local** vanilla server (tap + RandTap recording, Steam auth
skipped for loopback), and every session is replayed against rsf-server with `tools/replay` for
the per-action diff. Coverage of vanilla's client→server surface steers what the bots do next.

Decisions (2026-10-28, with the user):
- **Multi-bot:** the vanilla-side mod skips Steam ticket checks for loopback connections on our
  local staging server only (convar-gated), so N bots join with fake SteamIDs. Never used on
  any public server. The headless client's loopback-only rule still applies.
- **Generator:** hybrid. Admin commands set up a situation; a randomized loop picks valid
  actions for that state, biased to surface entries no session has exercised. Short templates cover
  multi-step flows (raid, revive, trade, sleeper loot).
- **Runs:** continuous batches, one vanilla per install clone (`--vanillas`), replays pipelined
  behind play, stopped by a stop file (docs/net/BOTFARM-RUN.md § Lanes and pipeline).
- **Findings:** a ranked report grouped by cause; the user/main session triages and dispatches
  ports. Each kept session becomes a regression case.

## Pieces and contracts

| Piece | Where | Output |
|---|---|---|
| Wire surface | `rsre surface <build>` | `data/surface/<build>/surface.json` (checked in: names, types, guards; no code) |
| Vanilla mod: loopback auth, handler coverage, markers | `tools/tap` (RsfTap) | `coverage.jsonl` beside `tap.jsonl`; `rsf.mark` markers in the tap stream |
| Bot engine | `crates/rsf-client` (`bot/`), `rsf-client bot …` | client sessions; `bot.jsonl` (intent log) |
| Multi-session replay from any save | `tools/replay` | one report per run, all sessions in one lockstep sim |
| Orchestrator + report | `tools/botfarm` (docs/net/BOTFARM-RUN.md) | `out/botfarm/<run>/…`, `report.md`, `coverage.json` |
| Robustness fuzzer (ours only) | `tools/fuzz` | crash/panic/hang cases under `out/fuzz/` |

### surface.json
```json
{ "build": 26139947,
  "summary": { "rpcs": 638, "rpcs_static": 632, "rpcs_static_pct": 99.1, "console": 2394, … },
  "messages": [ { "type": "Tick", "id": 15, "wire": 155, "handler": "ServerMgr::OnPlayerTick(Network.Message)",
                  "args": [ {"read": "Proto", "name": "?", "proto": "PlayerTick"} ], "proto": "PlayerTick" } ],
  "rpcs": [ { "type": "RepairBench", "method": "ChangeSkin", "name": "ChangeSkin",
              "id": 1234567, "guards": [["IsVisible", 3.0], ["MaxDistance", 3.0]],
              "args": [ {"read": "Int32", "name": "inventoryId"}, {"read": "UInt64", "name": "?", "dynamic": true} ] } ],
  "console": [ { "name": "inventory.giveid", "admin": true, "var": false, "args": ["int","int"],
                 "method": "ConVar.Inventory::giveid(ConsoleSystem/Arg)" } ] }
```
`args` is the ordered sequence of `msg.read.*` calls the handler makes (`proto` on an arg and on the
rpc = the ProtoBuf message type it parses, schema.json's name), statically extracted. Unknown or
branchy reads are marked `"dynamic": true`; `"read": "?"` + `via` = a helper the walker did not enter.
`"guarded": true` on an arg = a return can come before it (and every later one).
`"async": true` on an rpc = an `async` handler (its exceptions never reach the generated catch).
Null/false fields are omitted. Console: `var` = a convar (one optional value arg), `dynamic` = args
not positional-constant, `global` = owns its bare short name. Exact rules: tools/rsre/README.md § surface.

### coverage.jsonl (vanilla side, one line per handled client message)
```json
{"t": 12.345, "conn": 3, "user": 76561190000000000, "kind": "rpc", "type": "BoxStorage",
 "name": "RPC_OpenLoot", "id": 1234567, "ent": 8853, "ok": true, "reject": null}
```
`kind` is `rpc` or `console`; a kick or AntiHack event outside any handled message gets a line
of its own with `kind` `kick` / `antihack`. `conn` is the connection guid (tap.jsonl's `conn`),
`user` the SteamID. RPC: `type` = the target entity's runtime class, `id` = the RPC name id
(surface.json `id`), `name` = `StringPool` name. Console: `name` = the command's full name, `type`/
`id`/`ent` null. `ok` is false when a guard or the handler rejected the call; `reject` gives the
guard (`IsVisible`, `MaxDistance`, `CallsPerSecond`, …), `no-entity`, `unhandled`,
`PermissionDenied` / `CommandNotFound` / `dropped`, `exception: <T>`, `kick: <msg>` or
`antihack: <Type>…`. `t` is on the tap stream's clock. Details: docs/net/TAP.md § Handler coverage.

### Markers
The `rsf.mark <label>` server console command writes a marker record into the tap stream,
`{"t":…,"kind":"mark","label":"…"}` (label without quotes, backslashes or control characters);
readers use `rsf_net::tap::parse_line`, which skips kinds it doesn't know. The
orchestrator marks each scenario's start and end, and saves the world (`server.save`, then copies
the `.sav`) right before the start marker. The replay replays exactly that window from that save.

### Recipient lists (tap.jsonl)
A packet with several recipients is written once, under its first; since the botfarm the line
also lists every recipient's guid: `"conns":[g1,g2,…]` (`rsf_net::tap::Record::conns`), so each
bot's replies can be cut out (`capdiff::session`). Older captures lack it; the replay then gives
each such line to every session in game.

### Replay CLI and report.json
```
replay <tap.jsonl> --fast --session all [--from-mark <start> --to-mark <end>] --save <window .sav>
    --server "+moderatorid <id> … (one per bot)" --out DIR
```
`DIR/report.json`: `totals`, `connections[]` (`conn`, `userid`, `start`, `first_divergence`,
`first_cause`, `report` with every action), `causes[]` (`kind`, `target`, `reason`, `count`,
`actions` = `[conn, n]`), most frequent first. Exit 0 = no connection diverged. Exact shape:
docs/net/replay/SESSIONS.md § Several sessions.

### coverage.json (written by the orchestrator, `out/botfarm/coverage.json`; read by the bots, § coverage.json (bot input))
```json
{ "build": 26139947, "scenarios": 12,
  "rpc":     { "StorageContainer.RPC_OpenLoot": { "count": 3, "exercised": 4, "verified": 2, "diverged": 1,
                                                  "rejects": {"IsVisible": 1}, "first": "<run>/s3" } },
  "console": { "chat.say": { … } },
  "message": { "Tick": { … } } }
```
Keys are surface.json's: `Type.Name` (the declaring type, found up the target's base-class chain)
and the command's full name. `count` = calls vanilla accepted, what the bots steer by (the gap set
is every surface entry with `count` 0); `verified` / `diverged` = calls whose replayed action got
equal / different responses from ours. Off-surface calls get `?`-prefixed keys. Accumulates across
runs; details in docs/net/BOTFARM-RUN.md.

### Bot CLI
```
rsf-client bot --server 127.0.0.1:PORT --bots N [--groups G] --scenario <name|auto|reach|gaps> --seed S
    --surface data/surface/<build>/surface.json [--coverage coverage.json] [--auth steam|loopback]
    [--duration SECS] [--out DIR] [--rallies rallies.json]
```
`--groups G` (2026-10-29): G isolated groups of N bots, each at its own rally spot from
`--rallies` (`rsf-client rallies --map F.map --out F`, JSON `[[x, z], …]`); bot `i` (0 ≤ i < G·N)
is in group `i % G`, so every bot id the server must know is `76561190000000000 + i` for all G·N.
`--auth loopback` sends a fake SteamID (76561190000000000 + i) with a placeholder ticket of 32 zero
bytes (DevAuth's; vanilla kicks an empty one at OnGiveUserInformation and one under 32 bytes at
ConnectionAuth). Join bots ~2 s apart: vanilla's RakNet answers ID_IP_RECENTLY_CONNECTED to a
second connect from 127.0.0.1 inside a short window. Bots are admins (the orchestrator puts their
IDs in the server's users.cfg: `tap-run.ps1 -LoopbackAuth -Owners …`) so setup can use console
commands. Also: `--auth dev` (rsf-server, `+rsf.auth dev` and `+moderatorid <id>` per id), `--map F.map` (terrain; needed
to keep feet on the ground), `--rally x,z`, `--truth`, `--explore`; the surface defaults to
`data/surface/26139947/surface.json`. Details and `bot.jsonl`: docs/client/HEADLESS-CLIENT.md § Bots.
Setup commands (2026-10-29): besides `teleportpos` and `inventory.giveid`, bots run admin
`entity.spawn <prefab file name> <x,y,z> <dir>` and `entid kill <id>` inside the window, and query
admin convars (no value). rsf-server runs both commands (`conn/admin_entity.rs`) and the replay
remaps `entid`'s id, so a spawn replays from the same save. Scenario `reach` = mostly reach steps.

### coverage.json (bot input)
Times each surface key was exercised; key = `<rpc type>.<rpc name>` (surface.json `type`/`name`)
or the console command's full name. The bot reads `{"key": n}`, `{"key": {"count": n}}`,
`["key", …]` (each listing = 1), or any of those nested under one level (`{"rpc": {…},
"console": {…}}`). Missing or 0 = unexercised.
