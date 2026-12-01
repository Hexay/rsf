# rust_server_framework

From-scratch server + headless client for Facepunch's Rust, in Rust. Private non-EAC servers;
parity first. Direction, decisions and Phase 0 findings: `research/00-SYNTHESIS.md`. Tooling plan:
`research/11-parity-tooling.md`.

## Layout

- `tools/rsre/` — per-build decompile + method index + differ (C#). See its README.
- `crates/rsf-proto` — ProtoBuf codecs; `src/generated/` is protogen output, never edit.
  `tools/protoschema` (C#) → `data/schema/<build>/schema.json` (checked in) → `tools/protogen`.
  See `docs/proto/PROTO-PIPELINE.md`.
- `crates/rsf-net` — game message layer (ids, NetRead/NetWrite codec, typed payloads).
  `tools/tap/` captures vanilla traffic; `capcheck` round-trips it — see `docs/net/TAP.md`.
- `crates/rsf-raknet` — sans-IO RakNet (Rust + Bedrock profiles), forked from acacia-raknet.
  Facepunch's wire is all-LE + u32 datagram timestamps (`Profile::RUST`); verify layout changes
  with `task raknet:interop` — see `docs/net/RAKNET.md`.
- `crates/rsf-server` — from-scratch server (bevy_ecs sim thread + tokio/RakNet net thread).
  Ported functions carry `/// port: Type.Method` — see `docs/server/SERVER.md`.
  Auth (`conn/auth/`): `+rsf.auth steam` (default, Steamworks ticket check) or `dev` (fake
  SteamIDs: every script/harness launch of the binary passes it) — SERVER.md § Connection lifecycle.
  `+rsf.save out/m2-26139947/proceduralmap.1000.12345.289.sav` restores vanilla's world
  (`task m2:sav`); `+rsf.truth`/`rsf.colliders`/`rsf.building` default to build 26139947's
  outputs (`config::DEFAULT_*`); 25675327 data (`out/m2`, `out/*/25675327`) needs explicit flags,
  as `task replay` and `tools/capdiff-run.ps1 -Build` pass. Gather loop (physics, AntiHack, melee, gather,
  loot, spawns): `docs/server/GATHER.md`. Crafting (`craft/`, `craft.*`, workbench level,
  blueprints.json): `docs/server/CRAFTING.md`. Stability (`stability/`): `docs/server/STABILITY.md`.
  Persistence (`persist/`: `.sav` writer, load of our saves, sleepers; `+rsf.persist <path>`; a new
  entity type opts in through its `Save` part + `ServerInit`): `docs/server/PERSISTENCE.md`.
  Metabolism, medical tools, dropped-item physics (`metabolism/`, `item_physics/`; heat sources =
  `TemperatureTrigger`/`ComfortTrigger` components): `docs/server/METABOLISM.md`. Weather
  (`rsf_io::climate`, truth weather.json, rain grace): `docs/server/WEATHER.md`. PhysX
  dropped items (`item_physics/physx/`, `+rsf.physx 1`, cargo feature `physx`, off by default):
  `docs/server/PHYSX.md`. Base life
  (`base/`: doors, code/key locks in entity slots, boxes, bags/respawn, ovens; extra data =
  `out/building/<build>/extra.json` from `placebake --extra`): `docs/server/BASE.md`. Animals
  (`animal/`: BaseNPC2 damage, corpse + gather, bites; no AI — replays pin movement/montages/bites,
  `rsf.pins` `animals`): `docs/server/ANIMALS.md`; brain port (`crates/rsf-ai` FSMs,
  `crates/rsf-nav` over vanilla's libRustNative): `docs/server/AI.md`. Player-type NPCs (`npc/`: scarecrows,
  scientists, shopkeepers; damage, corpse; no AI — replays puppet them, `rsf.pins` `npcs`):
  `docs/server/NPCS.md`; Gen1 brain port (`crates/rsf-npc`, not wired): AI.md § Gen1 NPC brains. Vehicles and siege weapons (`vehicle/`: update
  RPCs, mounting, loot RPCs, hurt triggers, siege pull/reload/door, siege guns; replays pin rigid-body poses, collisions, mount
  decisions, helicopter deaths; anchors/triggers = truth components.json): `docs/server/VEHICLES.md`.
  Scheduled events (`events/`: EventSchedule, airdrop plane/signal/drop; truth events.json;
  `task events:world`): `docs/server/EVENTS.md`. Patrol heli (`events/heli/`, truth heli.json):
  `docs/server/HELI.md`. Bradley (`events/bradley/`, truth bradley.json, `task bradley:world`):
  `docs/server/BRADLEY.md`.
  Turrets (`clocks/turret.rs` idle sweep, `clocks/sentry/` NPC sentry targeting and fire;
  replays only): `docs/server/TURRETS.md`. Server occlusion (`occlusion/`; grid = vanilla's `.dat` from `task occlusion:grid`, read not
  generated): `docs/server/OCCLUSION.md`. Child entities and the kill cascade (`children/`; data =
  truth `children.json`): `docs/server/CHILDREN.md`. Player parenting via `TriggerParent`
  (`parent/`: local tick space, parent id on the wire, 5 s AntiHack pause on leaving; volumes =
  truth components.json): `docs/server/PARENTING.md`. Deployable/electrical RPC families
  (`deployable/`: guards from surface.json, one folder per family): `docs/server/DEPLOYABLES.md`.
  ServerUsers (`users/`: bans/owners/mods in
  `server/<identity>/cfg`, `+rsf.cfgdir none` for tools, `+moderatorid <id>`), moderation commands
  (`admin/`), the command-source entry point (`console::run`), stdin console and WebRCON (`rcon/`,
  `+rcon.password`): `docs/server/ADMIN.md`. Clans (`clans/`: ClanManager RPCs, SQLite `clans.289.db` as vanilla's; replays seed from `window.clans.db`): `docs/server/CLANS.md`. Farming (`farming/` over
  `crates/rsf-farm`, vector-checked; plants.json + tod.json from truth; replays pin restored
  plants' RunUpdate phase, `plant_ticks`; `+rsf.scenario` world compare): `docs/server/FARMING.md`.
- `crates/rsf-server/src/building` — planner `DoPlace` placement (sockets, socket mods, deploy
  volumes, proximity), blocks/deployables/seeds, `BuildingManager`, the hammer (upgrade, rotate,
  demolish); data = truth building.json (parsed once, `building::source`, sockets shared with
  stability) + `out/building/<build>/placement.json` (`task building:bake`, tools/placebake) — see
  `docs/server/BUILDING.md`. Item consumption (Take/GetAmount/UseItem): `item::take` only.
- `crates/rsf-physics` — server physics queries (BVH, heightfield, Unity layers, PhysX-exact mesh
  raycast); `colliders5.bin` baked per build with `task physics:scene physics:bake physics:bv4` (road meshes
  from a vanilla scene dump per world) — see `docs/physics/PHYSICS.md`.
  Terrain collider = `.map` "terrain" layer; `GetHeight` = "height" layer.
- `crates/rsf-antihack` — vanilla movement AntiHack over rsf-physics; oracle = `tools/ahtap` +
  `tools/antihack-oracle.ps1` + `ah-replay`, pinned traces in `tests/trace_regression.rs` — see
  `docs/antihack/ANTIHACK.md`. The server depends on it with `default-features = false`.
- `crates/rsf-client` — headless client. Joins only 127.0.0.1 (enforced in the library); against
  vanilla it needs Steam running and logged in — see `docs/client/HEADLESS-CLIENT.md`.
- `crates/rsf-map` — `.map` parser (world records + raw layers); byte layout in its README.
  No out-of-repo path dependencies — keep it that way.
- `crates/rsf-assets` — mmap Unity bundle reader for the graphical client and the physics bake
  (forked from rustmap-assets); reads the player's own client install, never ships assets. `rsf-assets-scan`
  checks a build — see `docs/design/CLIENT.md`.
- `tools/bench` + `rsf-game --bench <scene>` — Facepunch's client benchmark scenes run from the
  install (no server), JSON reports + `bench compare`, Tracy via `--features tracy` — see
  `docs/client/BENCH.md`.
- `tools/capdiff` — one vanilla player session vs one of ours; allow-list `data/capdiff-allow.toml`
  (every entry needs a one-line reason) — see `docs/net/CAPDIFF.md`.
- `tools/replay` — re-sends a real client's vanilla corpus session to rsf-server on its original
  timeline and diffs our responses per action, with our rejection reasons; allow-list
  `data/replay-allow.toml` — see `docs/net/REPLAY.md`. Corpus index: `docs/corpus/CORPUS.md`.
  Many entries moved by 1–3: `replay randdiff` the two runs' draw logs; order dependence:
  `regress run --canary default` — REPLAY.md § Draw log, § Order canaries.
  Which tool answers which divergence question (watch, firstdiv, spawndiff, probes, oracle,
  wave attribution): REPLAY.md § Which tool — reach for it before a hand-written trace.
  Regression set: pinned botfarm/repro windows, `data/regress/*.toml` → `out/regress/`, ratcheted
  (`task regress`, in the gate; `task regress:pin`) — REPLAY.md § Regression set.
- Trace oracle: vector probes (`data/vector-probes/`) + scenarios (`data/scenarios/`) →
  `tools/vectors-run.sh` → `data/vectors/<Type.Method>.jsonl` (crates/rsf-vectors); a port is
  checked offline by `task vectors`. `crates/rsf-io` = electricity power flow (engine-free;
  the server's `io/` drives it, docs/server/DEPLOYABLES.md § IO graph); `crates/rsf-deploy` =
  small deployable families, a module each (`signs`: docs/server/DEPLOYABLES.md § Signs; `doors`:
  BASE.md § Doors); `crates/rsf-vehicle` = engines, fuel, driver input (docs/server/VEHICLES.md
  § Engines and fuel) — see `docs/net/PROBES.md` § Vectors, § World check.
- `tools/modscan` — Oxide plugin / HarmonyMod API usage scanner (Roslyn over the install's assemblies);
  inputs `tools/modscan/fetch.sh`, `task modscan` → `out/modscan/` — see `research/12-mod-compat.md`.
- `crates/rsf-plugins` + `dotnet/` — Oxide/uMod plugin host (`+rsf.plugins <dir>`, off by default):
  embedded CoreCLR, Oxide built from source (`task plugins:build`, never vendored), stand-in
  Assembly-CSharp; top-50 load check `task modscan:load` (background) → `out/modscan/load.md` —
  see `docs/server/PLUGINS.md`.
- `tools/fuzz` — robustness fuzzer, ours only: junk/adversarial input into the in-process Sim and
  rsf-raknet's state machine; minimized cases in `out/fuzz/<sig>/`, `task fuzz -- --seconds N`,
  `fuzz repro <case.json>`; allow-list `data/fuzz-allow.toml` — see `docs/server/FUZZ.md`.
- `tools/botfarm` — bot scenarios on local staging vanilla (loopback auth), each window replayed
  against ours; coverage of surface.json + ranked divergences in `out/botfarm/<run>/report.md`,
  until `out/botfarm/STOP` (`task botfarm`, background; `--world bigmap` = 2000/2026, buildable
  ground) — see `docs/net/BOTFARM-RUN.md`
  (design: `docs/design/BOTFARM.md`). `botfarm repro`: warm vanilla + one scripted bot window
  replayed against ours, ~15–30 s per run (`task repro:up|run|down`) — see `docs/net/REPRO.md`.
- `tools/il2cpp/` — client `GameAssembly.dll` decompiler (Ghidra headless, on-demand functions,
  raw xrefs, literal decryption): `task il2cpp:setup -- <build>`, `task il2cpp:serve`
  (background), `task il2cpp -- decomp|find|refs|sym|sig`. Read client formulas here instead of
  assuming them; traced results in `research/il2cpp/` — see `tools/il2cpp/README.md`.
- `tools/truth/` — in-server data extractor (Harmony mod); output `out/truth/<build>/`, never
  tracked — see `docs/truth/TRUTH-EXTRACTOR.md`.
- `crates/rsf-host`, `bridge/`, `mods/`, `wit/` — **stopped** Harmony-bridge MVP. Kept for reference;
  the wasm mod host (`crates/rsf-host/src/mods/`, `wit/`) is to move into the server's plugin system.
- `docs/` — results and specs. `research/` — research reports. `out/` — gitignored outputs,
  including `out/decomp/` (Facepunch's code: never commit, never copy into tracked files).

## Commands

`task rsre -- <args>` · `task rsre:test` · `task truth` / `task tap` (background) · `task capcheck` · `task test` · `task lint` · `task spike` / `task selftest`
(bridge; boot a staging server on ports 28915-28917 — run in background).

## Rules

- Network protocol is 2635 since 26139947 (2634 before; 289 = save protocol); confirm per build
  from the decompile (`Rust.Protocol.network`, `rsf_net::PROTOCOL`).
- Find vanilla code with `task rsre -- xref <build> rpcs|convars|callers <T::M>|writes <T::f>|…`.
- New game build: `rsre snapshot`, `task ledger -- <new> --since <old>` (re-check every port it
  lists), `task proto:schema proto:gen proto:sav proto:gate`, `task truth`,
  `task tap capcheck`, `task physics:bake building:bake`. Generated codecs and bakes are
  build-pinned: capture on the build they target.
- Build ids come from `<library>/steamapps/appmanifest_258550.acf` — see `tools/rsre/README.md`.
- capdiff reference = a REAL client on vanilla (`out/tap/25675327-realclient`), never our headless
  client — see `docs/net/CAPDIFF.md`.
- After a gather/melee change: `task capdiff:gather` — `note.inv` amounts must equal vanilla's —
  and `task replay` (25675327 session) + `task replay:new N=1|2` (26139947 sessions; lockstep, seconds; `RT=1` = real time over RakNet).
  Whole server gate (four replays in parallel + tests + clippy, `--profile sim`, ~45 s warm): `task gate TAG=x`.
- Landing a branch: `tools/merge-queue.sh add <branch>`, then background `tools/merge-queue.sh wait
  <branch>` (systemd `rsf-merge-queue`; REPLAY.md § Merge queue). No hand merge-waves while it runs.
- A bug a real client hit: replay its session first (`task replay`); the first divergence plus the
  `rsf_server::validate` lines name the cause. New manual sessions go in `docs/corpus/CORPUS.md`.
- After a server change touching the join: `task capdiff`. M1 CI: `task m1`. Manual real-client
  join: `docs/server/REAL-CLIENT-JOIN.md`.
- .NET-metadata tools are C# (.NET 9 + Cecil); everything consuming their output is Rust.
- Pinned `ilspycmd` 9.0.0.7889 and ICSharpCode.Decompiler 9.0.0.7889 move together.
- `C:\steamcmd` is the newest install (shared with other sessions); `C:\rust-builds\` holds archives.
  Never deploy into an install while a server from it runs.
- Linux: install = `/srv/agents/work/rust-builds/<build>` (DepotDownloader, pinned manifests), then
  `task truth m2:sav bake:all` — see `docs/truth/LINUX-INSTALL.md`.
