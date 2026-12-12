# rust_server_framework

From-scratch server + headless client for Facepunch's Rust, in Rust. Private non-EAC servers; parity first.
Direction: `research/00-SYNTHESIS.md`; tooling plan: `research/11-parity-tooling.md`.

## Layout

- `crates/rsf-server` — the server (bevy_ecs sim + tokio/RakNet net); ported fns carry `/// port: Type.Method`.
  Subsystems, folders, data, flags: `docs/server/SERVER.md` § Subsystem index.
- `crates/rsf-proto` — ProtoBuf codecs; `src/generated/` is protogen output, never edit. `tools/protoschema` (C#) →
  `data/schema/<build>/schema.json` (checked in) → `tools/protogen` — see `docs/proto/PROTO-PIPELINE.md`.
- `crates/rsf-net` — game messages; `tools/tap/` captures vanilla, `capcheck` round-trips it — see `docs/net/TAP.md`.
- `crates/rsf-raknet` — sans-IO RakNet; wire is all-LE + u32 datagram timestamps (`Profile::RUST`); layout changes:
  `task raknet:interop` — see `docs/net/RAKNET.md`.
- `crates/rsf-physics` — `colliders5.bin` per build via `task physics:scene physics:bake physics:bv4`. Terrain collider =
  `.map` "terrain" layer; `GetHeight` = "height" — see `docs/physics/PHYSICS.md`.
- `crates/rsf-antihack` — movement AntiHack; oracle `tools/ahtap` + `ah-replay`, traces in `tests/trace_regression.rs`;
  server uses `default-features = false` — see `docs/antihack/ANTIHACK.md`.
- `crates/rsf-client` — headless client; joins only 127.0.0.1 (library-enforced); vs vanilla needs Steam logged in — see `docs/client/HEADLESS-CLIENT.md`.
- `crates/rsf-map` — `.map` parser (layout in README). No out-of-repo path dependencies.
- `crates/rsf-assets` — Unity bundle reader; reads the player's install, never ships assets; `rsf-assets-scan` — see `docs/design/CLIENT.md`.
- Trace oracle: `data/vector-probes/` + `data/scenarios/` → `tools/vectors-run.sh` → `data/vectors/<Type.Method>.jsonl`
  (crates/rsf-vectors); `task vectors` checks ports offline — see `docs/net/PROBES.md` § Vectors, § World check.
- `crates/rsf-plugins` + `dotnet/` — Oxide host; Oxide built from source (`task plugins:build`), never vendored — see `docs/server/PLUGINS.md`.
- `tools/rsre/` — per-build decompile, method index, differ (C#) — see its README.
- `tools/replay` — re-sends a vanilla session to ours, diffs per action; allow-list `data/replay-allow.toml`; regression set
  `data/regress/*.toml` (`task regress`, `task regress:pin`); REPLAY.md § Which tool before any hand trace — see `docs/net/REPLAY.md`, `docs/corpus/CORPUS.md`.
- `tools/capdiff` — vanilla vs ours session; allow-list `data/capdiff-allow.toml` (one-line reason each) — see `docs/net/CAPDIFF.md`.
- `tools/botfarm` — bots on staging vanilla, windows replayed vs ours (`task botfarm`, background; stop: `out/botfarm/STOP`; `--world bigmap` = 2000/2026, buildable)
  — see `docs/net/BOTFARM-RUN.md`. `botfarm repro` (`task repro:up|run|down`) — see `docs/net/REPRO.md`.
- `tools/fuzz` — ours-only fuzzer (`task fuzz -- --seconds N`) — see `docs/server/FUZZ.md`.
- `tools/modscan` — Oxide/HarmonyMod API scanner (`task modscan`) — see `research/12-mod-compat.md`.
- `tools/bench` + `rsf-game --bench <scene>` — client benchmarks — see `docs/client/BENCH.md`.
- `tools/il2cpp/` — client `GameAssembly.dll` decompiler (Ghidra); read client formulas here, don't assume; results in `research/il2cpp/` — see `tools/il2cpp/README.md`.
- `tools/truth/` — in-server extractor → `out/truth/<build>/`, never tracked — see `docs/truth/TRUTH-EXTRACTOR.md`.
- `crates/rsf-host`, `bridge/`, `mods/`, `wit/` — **stopped** Harmony-bridge MVP, kept for reference; its wasm mod host
  (`crates/rsf-host/src/mods/`, `wit/`) moves into the server's plugin system.
- `out/` is gitignored; `out/decomp/` is Facepunch's code: never commit or copy into tracked files.

## Commands

`task rsre -- <args>` · `task rsre:test` · `task truth` / `task tap` (background) · `task capcheck` · `task test` · `task lint`

Builds: rsf-game only via `cargo fid` (any other flags/package set rebuilds Bevy, ~9 min cold; a
`cargo fid` edit rebuild is ~10 s). Agent/worktree target dirs: `sh tools/seed-target.sh iter|sim
<dir>` first, never a cold build.

## Rules

- Agent brief: docs/net/FIX-AGENT-BRIEF.md (every agent reads it first).
- Network protocol 2635 since 26139947 (2634 before; 289 = save protocol); confirm per build (`Rust.Protocol.network`, `rsf_net::PROTOCOL`).
- Find vanilla code: `task rsre -- xref <build> rpcs|convars|callers <T::M>|writes <T::f>|…`.
- New game build: `rsre snapshot`, `task ledger -- <new> --since <old>` (re-check every port listed),
  `task proto:schema proto:gen proto:sav proto:gate`, `task truth`, `task tap capcheck`, `task physics:bake building:bake`.
  Codecs and bakes are build-pinned: capture on the build they target.
- Build ids: `<library>/steamapps/appmanifest_258550.acf` — see `tools/rsre/README.md`.
- Install = `/srv/agents/work/rust-builds/<build>` (DepotDownloader, pinned manifests), then `task truth m2:sav bake:all` —
  see `docs/truth/LINUX-INSTALL.md`. Never deploy into an install while a server from it runs.
- Server data defaults to build 26139947; 25675327 data needs explicit flags — SERVER.md § Subsystem index.
- capdiff reference = a REAL client on vanilla (`out/tap/25675327-realclient`), never our headless client.
- After a gather/melee change: `task capdiff:gather` (`note.inv` amounts must equal vanilla's), `task replay` (25675327) +
  `task replay:new N=1|2` (26139947; lockstep; `RT=1` = real time over RakNet). Whole gate: `task gate TAG=x` (~45 s warm).
- A real-client bug: replay its session first (`task replay`); first divergence + `rsf_server::validate` lines name the cause.
  New manual sessions go in `docs/corpus/CORPUS.md`.
- Join changes: `task capdiff`. M1 CI: `task m1`. Manual real-client join: `docs/server/REAL-CLIENT-JOIN.md`.
- .NET-metadata tools are C# (.NET 9 + Cecil); consumers are Rust. `ilspycmd` and ICSharpCode.Decompiler stay pinned together at 9.0.0.7889.
