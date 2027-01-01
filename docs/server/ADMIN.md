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

## Cfg files (`config/boot.rs`, `console/cfg_files.rs`, `conn/convar_index.rs`)

`serverauto.cfg` and `server.cfg` in the same folder as users.cfg. Only `main.rs` reads them (`init_config`); `from_args`
alone (replays, det runs, bots) never does, and neither does `+rsf.cfgdir none`.

- Order (Bootstrap.cs:182-191, :314, :328; Server.cs:1364): command line, `serverauto.cfg`, `server.cfg`, users/bans, command
  line again, then the world. So the command line wins over `server.cfg`, which wins over `serverauto.cfg`. A *replicated*
  variable (`decay.upgrade_*`, `server.motd`, …) is the exception: vanilla runs its `+x` as the client's and sets nothing, so the
  file wins. Ours still takes such a `+x` when no file sets it (TODO(exact)).
- Lines: split at `\n`, trimmed, empty ones and those starting with `#` skipped (`//` is an unknown command). One value per line, quoted
  if it has spaces. A name without a class (`pve true`) is the first class's that has it. UTF-8, a byte order mark is fine.
- Before the scene is loaded `env.*` time and most `weather.*` can't be set, by a file or the command line (`needs_scene`);
  `server.readcfg` on the running server sets them.
- Vanilla prints nothing for a bad line. Ours logs each setting taken and names each line skipped, and why.
- Commands in the file (`ownerid`) run once the world is loaded, after users.cfg. Vanilla runs them before it, and their save
  empties users.cfg and bans.cfg down to the file's own ids.
- `serverauto.cfg` is written whole by `server.writecfg` and at a boot without a `server.server_id` (a new one is made): every saved
  variable in `ConsoleGen.All`'s order (`gen_order`), so comments and unknown lines in it go, as in vanilla. `server.cfg` is never written.
  All cfg files are written to a temporary file and renamed; a file that can't be read or written stays as it is.
- Of our own settings a cfg file takes `rsf.physx`, `rsf.physx.rides` and `rsf.physx.thrown`, at boot only. They belong in
  `server.cfg`: a rewritten `serverauto.cfg` drops them.
- There is no `exec` in this build. `rcon.password` is no variable: command line only.
- Tests: `unit/config_boot.rs` (with a vanilla boot's files, `tests/server/servercfg/`), `tests/users_cfg.rs`.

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
| server.readcfg / server.writecfg | – / yes | § Cfg files |
| mute `<player> [dur]` / unmute / mutelist | – | `ChatMute` flag; expiry swept each 60 s; mute state not persisted (TODO) |
| status, players, say | – | ping/violation/kicks/queue columns are 0 |

Player life commands `kill` / `injure` / `recover`: `combat::commands`, see COMBAT.md.

## Teams (`crates/rsf-server/src/teams/`)

`RelationshipManager.PlayerTeam`s: loaded from the save's `teamList` (`teams::load`), created by
`relationshipmanager.trycreateteam` (admin) or the manager's `TryCreateTeam` RPC; `currentTeam`
is read off `playerToTeam` (snapshot: the id to owner/admin/disk, else -1).
- Commands (`console.rs`): `promote_id`, `leaveteam`, `acceptinvite`, `rejectinvite`,
  `kickmember`, `sendinvite <net id>` (7 m), `sendofflineinvite <steamid>`. TODO: `promote`
  (look-at raycast), `addtoteam`, `forceaddtoteam`, `fakeinvite`, `createAndAddToTeam`,
  map notes/pings in the team info, team persistence in our own saves.
- Sends (`update.rs`): `CLIENT_ReceiveTeamInfo` on every membership/leader change, 1 s after
  EnterGame (`DelayedTeamUpdate`; teamless → `CLIENT_ClearTeam`) and every 4 ± 1 s while awake;
  `CLIENT_PendingInvite` on invite, on answer (cleared) and at PlayerInit.
- Replays: vanilla's team-id counter lives in `relationship.289.db`, so pins `team_ids` give the
  next id; the randomized invoke follows pins `team_updates_by_user` (tools/replay `teams.rs`).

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
- `Source::Rcon { conn, ip, name }`: a WebRCON client, full rights (`FromRconConnection`).
- New source: add a variant, decide `is_admin`, call `console::run` on the sim thread and deliver
  the returned reply through the source's own channel.
- Server console: `RunningServer::with_stdin_console()` (`main.rs`) reads stdin on a thread into
  the sim inbox; EOF or a closed stdin ends the reader quietly. Its printed replies also stream
  to RCON.

## WebRCON (`crates/rsf-server/src/rcon/`)

Vanilla `Facepunch.RCon` + `Facepunch.Rcon.Listener` (Fleck), research/17 §6.

- Settings (command line only): `+rcon.password <pw>` (never a console variable), `rcon.port`
  (0 = `server.port`: TCP on the game's UDP port number), `rcon.ip` (empty = all interfaces),
  `rcon.web` (true; false = legacy Source RCON: TODO, RCON stays off), `rcon.print` (log each
  command as `[rcon] ip: line`), `rcon.maxconnections` 500 / `rcon.maxconnectionsperip` 5 (-1 =
  none). Empty or weak password (changeme, password, 123456, …) ⇒ RCON off with vanilla's
  message; < 8 chars ⇒ warning only. `RunningServer::rcon_addr()` = the bound address or `None`.
- Wire: `ws://host:port/<password>` — the raw request path must equal `/` + password. A wrong one
  (or a banned IP) gets Fleck's pre-handshake close frame and no 101; 5 failures ban the IP for
  300 s. Fleck's limiter: total/per-IP sockets, and a 5th accept from one IP inside 5 s is dropped.
- Client → `{"Identifier":7,"Message":"status","Name":"WebRcon"}` (any key case, numeric-string
  Identifier ok). Server → Newtonsoft-indented `{"Message","Identifier","Type","Stacktrace"}`,
  `Type` = Generic/Warning/Error/Chat/….
- Flow: listener (net thread's tokio runtime, `listener.rs`) → `SimInput::Rcon` → sim loop
  `rcon::run_command` → `console::run(Source::Rcon)`. The reply, and anything logged or broadcast
  while it runs (thread-local in `log.rs`), goes only to that client with its Identifier
  (`RCon.responseConnection`). Unknown command ⇒ no reply (`Option.Quiet`); ran with no output ⇒
  `Message: ""`.
- Console stream: `rcon::log::Layer` (installed in `main.rs` beside the fmt layer) sends every
  event to all clients, Identifier 0, ERROR → Error, WARN → Warning, else Generic.
- Chat: `Chat.Record` → `Type: "Chat"`, Identifier -1, `Message` = the indented `ChatEntry`
  JSON (player chat on any channel, `say`).
- Back-pressure: each client has a 2048-message queue (Fleck's pending-send cap); a full queue
  drops the client.
- `rcon.ban_ip <ip|cidr>` (kicks matching clients), `rcon.unban_ip`, `rcon.clear_rcon_failed_logins`;
  bans in `<cfg dir>/rcon-bans.cfg` (memory only with `rsf.cfgdir none`).
- TODO: legacy Source RCON, SSL (`rcon.ssl`), `print_rcon_*` tables, the `rcon.maxpasswordfailures`
  family as settings (fixed at vanilla's defaults), `chat.tail` history, `RecordPlayerAction`,
  Report/ClientPerf broadcasts.
