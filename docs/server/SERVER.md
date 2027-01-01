# rsf-server — settings, subsystem index, conventions

`crates/rsf-server`: library + binary. Decisions: docs/design/M1.md; lifecycle: research/08-protocol-handshake.md.
Vanilla citations: `out/decomp/<build>/src/` (default 26139947; rules in CLAUDE.md).
Reference: docs/server/SERVER-NET.md (threads, schedules, connection lifecycle, join order, client RPCs),
docs/server/SERVER-WORLD.md (map, safe zones, visibility, saved world, items, player snapshot).

```
cargo run -p rsf-server --features physx -- +rsf.map out/maps/proceduralmap.1000.12345.289.map +server.port 28015 +rsf.auth dev
```

Without `--features physx` (its sources: `tools/physx-fetch.sh`, once) no vehicle has a Rigidbody: PHYSX.md § The switch.

Settings are vanilla-style `+name value`: `server.ip`, `server.port` (28015), `server.queryport`
(0 = game port), `player.tickrate_sv` (16, clamped 16..=128), `server.tickrate` (10, accepted,
unused), `server.hostname`, `server.level` ("Procedural Map"), `server.levelurl`,
`server.leveltransfer` (true, vanilla's), `server.favoritesendpoint`, `server.maxplayers` (500),
`nexus.endpoint`, `server.seed` (only when the file name has none), `server.playertimeout` (60),
`rsf.map` (required), `rsf.auth steam|dev` (steam, SERVER-NET.md § Connection lifecycle step 3),
`server.authtimeout` (60), `server.strictauth_steam` (false), `rsf.maxconnectionsperip` (5), `rsf.spawn x,z` (0,0), `rsf.spawnpoint
x,y,z[,yaw]` (every spawn exactly there; docs/net/replay/HOW-IT-WORKS.md § How it works (Spawn alignment)), `rsf.capture <path>`
(tap-format JSONL of every packet, docs/net/CAPDIFF.md), `rsf.query` (true: Steam A2S_INFO,
`net/query.rs`), `rsf.save <path>` (a vanilla `.sav` of the map, SERVER-WORLD.md § World entities), `rsf.truth
<dir>` (`out/truth/26139947`, `config::DEFAULT_TRUTH`: items.json + entities.json, Facepunch data read at startup, never
tracked; missing → startup error), `craft.instant` (false; docs/server/CRAFTING.md), `rsf.persist <path>` (the world file: loaded
at startup when it exists, over `rsf.save`; written on `server.saveinterval` (600), the admin
`server.save` and shutdown, `server.savebackupcount` (2) backups — docs/server/PERSISTENCE.md),
`server.identity` / `rsf.cfgdir <dir|none>` (ServerUsers' bans.cfg/users.cfg) and any admin command
as `+moderatorid <id>` (docs/server/ADMIN.md). Stdin is the server console. Ctrl+C or SIGTERM kicks everyone
("Server Shutting Down"), saves and exits; a second signal changes nothing. Real client: docs/server/REAL-CLIENT-JOIN.md.

## Subsystem index

Folders are under `crates/rsf-server/src/` unless a crate is named; docs under `docs/server/` unless pathed.

| Subsystem | Folder | Doc | Key data / gotchas |
|---|---|---|---|
| Auth | `conn/auth/` | SERVER-NET.md § Connection lifecycle | `+rsf.auth steam` (default, Steamworks ticket check) or `dev` (fake SteamIDs; every script/harness launch of the binary passes it) |
| World restore, data defaults | `entity/saved.rs`, `config` | SERVER-WORLD.md § World entities | `+rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav` restores vanilla's world (`task m2:sav`); `+rsf.truth`/`rsf.colliders`/`rsf.building` default to build 26139947's outputs (`config::DEFAULT_*`); 25675327 data (`out/m2`, `out/*/25675327`) needs explicit flags, as `task replay` passes |
| Gather loop (physics, AntiHack, melee, gather, loot, spawns) | — | GATHER.md | after a change: the gather repro (GATHER.md § Verification) |
| Crafting | `craft/`, `craft.*` convars | CRAFTING.md | workbench level, blueprints.json |
| Building | `building/` | BUILDING.md | planner `DoPlace` (sockets, socket mods, deploy volumes, proximity), blocks/deployables/seeds, `BuildingManager`, hammer (upgrade, rotate, demolish); truth building.json parsed once (`building::source`, sockets shared with stability) + `out/building/<build>/placement.json` (`task building:bake`, tools/placebake) |
| Item consumption | `item::take` | — | Take/GetAmount/UseItem go through `item::take` only |
| Stability | `stability/` | STABILITY.md | sockets from `building::source` |
| Persistence | `persist/` | PERSISTENCE.md | `.sav` writer, load of our saves, sleepers; `+rsf.persist <path>`; a new entity type opts in through its `Save` part + `ServerInit` |
| Metabolism, medical tools, dropped-item physics | `metabolism/`, `item_physics/` | METABOLISM.md | heat sources = `TemperatureTrigger`/`ComfortTrigger` components |
| Weather | `rsf_io::climate` | WEATHER.md | truth weather.json, rain grace |
| PhysX bodies (vehicles, dropped items) | `item_physics/physx/` | PHYSX.md (§ The switch) | cargo feature `physx`; `rsf.physx` and `rsf.physx.rides` on for a live server, 0 in replays |
| Base life | `base/`; door logic `crates/rsf-deploy` `doors` | BASE.md (§ Doors) | doors, code/key locks in entity slots, boxes, bags/respawn, ovens; extra data = `out/building/<build>/extra.json` from `placebake --extra` |
| Animals | `animal/` | ANIMALS.md | BaseNPC2 damage, corpse + gather, bites; no AI: replays pin movement/montages/bites (`rsf.pins` `animals`) |
| AI brains | `crates/rsf-ai` (FSMs), `crates/rsf-nav` (over vanilla's libRustNative) | AI.md | |
| Player-type NPCs | `npc/`; Gen1 brains `crates/rsf-npc` (live behind `+rsf.npc.live 1`, NPCS.md § Live brains) | NPCS.md; AI.md § Gen1 NPC brains | scarecrows, scientists, shopkeepers; damage, corpse; replays puppet them by default (`rsf.pins` `npcs`) |
| Vehicles, siege weapons | `vehicle/`; `crates/rsf-vehicle` (engines, fuel, driver input) | VEHICLES.md (engines: VEHICLES-ENGINES.md) | update RPCs, mounting, loot RPCs, hurt triggers, siege pull/reload/door, siege guns; replays pin rigid-body poses, collisions, mount decisions, helicopter deaths; anchors/triggers = truth components.json |
| Scheduled events | `events/` | EVENTS.md; airdrop: EVENTS-AIRDROP.md | EventSchedule, airdrop plane/signal/drop; truth events.json; `task events:world` |
| Patrol heli | `events/heli/` | HELI.md | truth heli.json |
| Bradley | `events/bradley/` | BRADLEY.md | truth bradley.json, `task bradley:world` |
| Turrets | `clocks/turret.rs` (idle sweep), `clocks/sentry/` (NPC sentry targeting, fire) | TURRETS.md | replays only |
| Server occlusion | `occlusion/` | OCCLUSION.md | grid = vanilla's `.dat` from `tools/map-sav.sh`, read not generated |
| Child entities, kill cascade | `children/` | CHILDREN.md | truth `children.json` |
| Player parenting (`TriggerParent`) | `parent/` | PARENTING.md | local tick space, parent id on the wire, 5 s AntiHack pause on leaving; volumes = truth components.json |
| Deployable/electrical RPC families | `deployable/`, one folder per family | DEPLOYABLES.md | guards from surface.json |
| IO graph (electricity) | `io/` over `crates/rsf-io` (engine-free power flow) | DEPLOYABLES.md § IO graph | |
| Signs and small deployables | `crates/rsf-deploy`, a module each | DEPLOYABLES.md § Signs | |
| Farming | `farming/` over `crates/rsf-farm` (vector-checked) | FARMING.md | plants.json + tod.json from truth; replays pin restored plants' RunUpdate phase (`plant_ticks`); `+rsf.scenario` world compare |
| ServerUsers | `users/` | ADMIN.md | bans/owners/mods in `server/<identity>/cfg`; `+rsf.cfgdir none` for tools; `+moderatorid <id>` |
| Moderation, console, RCON | `admin/`, `console::run` (command-source entry point), `rcon/` | ADMIN.md | stdin console; WebRCON `+rcon.password` |
| Clans | `clans/` | CLANS.md | ClanManager RPCs; SQLite `clans.289.db` as vanilla's; replays seed from `window.clans.db` |
| Plugins (Oxide/uMod) | `crates/rsf-plugins` + `dotnet/` | PLUGINS.md | `+rsf.plugins <dir>`, off by default |
| Fuzzer | `tools/fuzz` | FUZZ.md | ours only; allow-list `data/fuzz-allow.toml` |

## Port ledger convention

Every function that ports a vanilla method carries a doc line

```rust
/// port: BasePlayer.PlayerInit — <what differs, if anything>
```

`Type.Method` is the C# type and method (nested types dotted, e.g.
`TerrainHeightMapJobs.HeightMapData.GetHeight01`). One method per `/// port:` line: rsre reads only
a line's first, so `A / B` left `B` unported (`porttags lint` rejects it, `porttags fix-multi` splits
it). A fn porting several takes one line each; the first is its `#[hit]`/`#[port]` tag.
Every `/// port:` fn needs `#[crate::probe::hit]` (or `#[port]`; `porttags lint --fix` adds it).
An overloaded method takes its parameter types touching the name: `/// port: WorldNetworking.SendWorldData(Connection)`.
`rsre ledger` resolves every tag and reports coverage and changed ports per update — see
`tools/rsre/README.md` § Port ledger.

## Sim thread

`runtime::sim_thread::spawn` builds `Sim` (Sim::new, install_world_data, determinism start) on
`rsf-sim` and runs the loop there; `RunningServer::spawn` returns only after that boot, and a boot
panic is its Err. Before, the sim was built on main and moved, so every thread-local set during
boot was invisible to the frames. Replays and tests are single-threaded, so only real servers
were hit. Audit of rsf-server's thread-locals and those of the crates it uses (2026-11):

- Broken before: `animal/brain/livestock` SHADOW (herd empty, so no livestock brains), `livestock/save_cache` CLEARED
  (live/cleared save-pose lost), `item/container_log` MOVED (boot loot fills' OnItemAdded/RemovedFromContainer lost).
- Worked around before, harmless now: rsf-plugins RUNNING (re-set each host frame; `lent()` was None until then),
  VIEW and altstack DONE (per thread by design).
- Unaffected (scoped to one call, or a cache): probe CTX/HOST/OPEN/CHAIN, rcon RUNNING/QUIET, FROM_SAVE, route_gate
  and rsf-plugins sites BODIES/ROUTING, OUTBOX, vector save_arg MSG_OUT/CHAIN_OUT, car_damage NOT_PROPAGATING,
  rand SPARE/DETACHED (every `lend_detached` is in a frame), predator_tick STAND_IN, io plugin_hooks SPARE, rsf-io cover SEEN.

Main-thread state: none. The RakNet socket and its tokio runtime live on `rsf-net`; Steam's
`Server::init` runs before spawn and `Auth` is `Send + Sync`; .NET now starts on the thread that calls it.
A new thread-local must be set on `rsf-sim` (in boot or a frame), never on main.

## Tests

Every rsf-server test lives under `tests/`, none in `src/`: the lib has `test = false`, so an edit
compiles the lib once, shared by `build` and `test`, plus the small test crates. Run them with
`cargo test --profile sim --no-default-features -p rsf-server` (without `steam` the lib is the same
unit as replay's). `tests/server/` is one target: `tests/server/tests/` holds the harness tests,
whose `crate::<module>` paths reach the lib through `main.rs`'s `use rsf_server::*`, and
`tests/server/unit/<a>_<b>.rs` holds the unit tests of `src/<a>/<b>.rs`. A test reaches the lib only
through `pub` items, so a new test makes what it needs `pub`; never add `#[cfg(test)]` to the lib
(`porttags lint` rejects it).
Filter: `--test server <name>`.

`tests/server/tests/` — tests through a headless harness (`harness.rs`: feed
`NetEvent`s at explicit times, decode the `NetCommand`s) per system: handshake, join order and
owner snapshot, client RPCs, visibility, movement/broadcast rate/group switch, disconnect/kick/shutdown/timeout,
world (load, height, checksum, spawn, World batching), schedule. Plus `tests/server/tests/loopback.rs`: the
real `RunningServer` on 127.0.0.1:0 and a raw rsf-raknet client doing the handshake, and
`tests/two_clients.rs` (the M1 CI test, `task m1`, ~4 s): two DevAuth rsf-clients join, wake, A walks 5 m,
each sees the other's player and B sees A's EntityPositions move.
`-- --ignored` adds the vanilla map and vanilla snapshot checks (need
`out/`). Vanilla parity of a whole join: `cargo run -p capdiff` on two captures (docs/net/CAPDIFF.md).
