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
- `crates/rsf-client` — headless client. Joins only 127.0.0.1 (enforced in the library); against
  vanilla it needs Steam running and logged in — see `docs/client/HEADLESS-CLIENT.md`.
- `crates/rsf-assets` — mmap Unity bundle reader for the graphical client (forked from
  rustmap-assets); reads the player's own client install, never ships assets. `rsf-assets-scan`
  checks a build — see `docs/design/CLIENT.md`.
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

- Network protocol is 2634 (289 = save protocol); confirm per build from the decompile.
- New game build: `rsre snapshot`, `task proto:schema proto:gen proto:sav proto:gate`, `task truth`,
  `task tap capcheck`. Generated codecs are build-pinned: capture on the build they target.
- Build ids come from `<library>/steamapps/appmanifest_258550.acf` — see `tools/rsre/README.md`.
- .NET-metadata tools are C# (.NET 9 + Cecil); everything consuming their output is Rust.
- Pinned `ilspycmd` 9.0.0.7889 and ICSharpCode.Decompiler 9.0.0.7889 move together.
- `C:\steamcmd` is the newest install (shared with other sessions); `C:\rust-builds\` holds archives.
  Never deploy into an install while a server from it runs.
