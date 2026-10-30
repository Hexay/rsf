# Admin: ServerUsers, moderation commands, server console

Vanilla 26139947 behaviour, spec in `research/17-auth-users-moderation.md` §1, §3–§7.

## ServerUsers (`crates/rsf-server/src/users/`)

- Groups None/Owner/Moderator/Banned/SkipQueue, one per SteamID; `expiry` ≤ 0 permanent, else
  Epoch seconds; an expired entry is dropped when looked up. Iteration order emulates .NET
  `Dictionary` (freed slots reused, most recent first), so files and ban lists print in vanilla's order.
- Files: `server/<server.identity>/cfg/{bans,users}.cfg` relative to the cwd (identity
  `my_server_identity`). `+rsf.cfgdir <dir>` moves them, `+rsf.cfgdir none` keeps everything in
  memory (replay, fuzz, botfarm, capdiff pass it). In-process `ServerConfig::new` = memory.
- Boot (`Sim::new`): `users::cfg::load` runs `bans.cfg` then `users.cfg` as quiet server-console
  scripts, then the command-line admin commands (`+moderatorid <id>`, repeatable) run as the server
  console. Vanilla runs those before Load; ours run after so their save keeps the files' users.
- Save rewrites both files with CRLF lines `banid <id> "<name>" "<notes>" <expiry>` /
  `ownerid|moderatorid|skipqueueid <id> "<name>" "<notes>"`, values line-break-stripped and
  quote-escaped. A vanilla users.cfg/bans.cfg loads and saves back byte-identical
  (`tests/users_cfg.rs`).
- Join (`conn/handshake.rs`): banned → "You are banned from this server[ for X] (notes)" after the
  SteamID/protocol checks; Owner = auth level 2, Moderator = 1 (DeveloperList 3: TODO). Spawn sets
  `IsAdmin` = auth level ≠ 0. Chat name colour by group.
- `users::is_banned(&mut World, steamid) -> bool` for other auth paths (family-share owner).

## Commands (`crates/rsf-server/src/admin/`)

All `[ServerVar]`: an admin source only. Saves = writes both cfg files.

| command | saves | notes |
|---|---|---|
| kick / skick / kickall | – | skick logs instead of broadcasting |
| ban `<player> [reason] [dur]` | yes | online player; family-share owner (`Connection.owner_id`) banned permanently |
| banid `<id> [name] [reason] [dur]` | no | online player kicked; owner banned for as long |
| unban, skipqueueid, removeskipqueue | no | skip-queue is data only (no queue) |
| moderatorid / ownerid / removemoderator / removeowner | yes | live `IsAdmin` + auth level; ownerid refused below auth level 2 |
| banlist, banlistex, listid | – | |
| server.writecfg | yes | serverauto.cfg: TODO |
| mute `<player> [dur]` / unmute / mutelist | – | `ChatMute` flag; expiry swept each 60 s; mute state not persisted (TODO) |
| status, players, say | – | ping/violation/kicks/queue columns are 0 |

Durations: `GetTimestamp` (number + s/m/h/d/w/M/Y, default hours; ≤ 315360000 relative).

## Command sources (`crates/rsf-server/src/console/`)

- `console::run(world, &Source, line) -> Option<String>` — the one entry point. `None`: nothing ran
  (unknown, or denied); `Some("")`: ran, no reply. Order: player commands (`Source::Client` with a
  player, `conn::console::run_player`), `admin::find`, convars.
- `Source::Client(ConnId)`: admin = `connected` and auth level ≠ 0. `Source::Server`: full rights
  (vanilla `Option.Server` = FromRcon).
- `console::run_server(world, line)`: Server source, reply (or "Command 'x' not found") printed
  to stdout. `console::run_file(world, text)`: quiet cfg script. `Sim::console(line)` wraps
  `run_server`; anything the command sends leaves with the next step.
- New source (WebRCON): add a variant (e.g. `Rcon { id: i32, client: … }`), make `is_admin` true
  for it, call `console::run` on the sim thread and send the returned reply with the request id
  through the source's own channel. Replies are return values, so no routing table is needed.
- Server console: `RunningServer::with_stdin_console()` (`main.rs`) reads stdin on a thread into
  the sim inbox; EOF or a closed stdin ends the reader quietly.
