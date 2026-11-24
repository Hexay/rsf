# rust_server_framework

From-scratch server + headless client for Facepunch's Rust, in Rust. Private non-EAC servers; parity first.
Direction and standing decisions: `research/00-SYNTHESIS.md`; port plan: `research/porting-plan.md`.
**Every agent reads docs/net/FIX-AGENT-BRIEF.md first**; how to work fast: docs/WORKFLOWS.md.

## Layout (details in each doc)

- `crates/rsf-server` — server (bevy_ecs + tokio/RakNet); ported fns carry `/// port: Type.Method` — docs/server/SERVER.md § Subsystem index.
- `crates/rsf-proto` — codecs; `src/generated/` is protogen output, never edit — docs/proto/PROTO-PIPELINE.md.
- `crates/rsf-net`, `crates/rsf-raknet` — messages (`capcheck`), sans-IO RakNet — docs/net/TAP.md, docs/net/RAKNET.md.
- `crates/rsf-physics`, `crates/rsf-antihack` — docs/physics/PHYSICS.md, docs/antihack/ANTIHACK.md.
- `crates/rsf-unity` — bit-exact Mathf/Quaternion/Vector3/Transform (re-exported as rsf-server `math::*`); call it, never hand-write Unity math.
- `crates/rsf-client` — headless client; joins only 127.0.0.1 (library-enforced) — docs/client/HEADLESS-CLIENT.md.
- `crates/rsf-map`, `crates/rsf-assets` — no out-of-repo path deps; read the player's install, never ship assets (docs/design/CLIENT.md).
- `crates/rsf-plugins` + `dotnet/` — Oxide host, built from source, never vendored — docs/server/PLUGINS.md.
- Vectors (`crates/rsf-vectors`, `task vectors`) — docs/net/PROBES.md § Vectors, § World check.
- `tools/replay` — vanilla session re-sent to ours; regress set `data/regress/` — docs/net/REPLAY.md (§ Which tool first), docs/corpus/CORPUS.md.
- `tools/botfarm` (+ `repro`), `tools/capdiff`, `tools/fuzz` — docs/net/BOTFARM-RUN.md, docs/net/REPRO.md, docs/net/CAPDIFF.md, docs/server/FUZZ.md.
- `tools/modscan` (research/12-mod-compat.md), `tools/bench` (docs/client/BENCH.md).
- `tools/rsre/` (decompile, xref, ledger), `tools/truth/` (→ `out/truth/<build>/`, never tracked), `tools/il2cpp/`
  (read client formulas there, don't assume) — their READMEs, docs/truth/TRUTH-EXTRACTOR.md.
- `crates/rsf-host`, `bridge/`, `mods/`, `wit/` — stopped Harmony-bridge MVP, reference only.
- `out/` is gitignored and shared by every worktree. `out/decomp/` is Facepunch's code: read only, never commit or copy into tracked files.

## Rules

- Network protocol 2635 since 26139947 (2634 before; 289 = save protocol); confirm per build (`rsf_net::PROTOCOL`).
- Find vanilla code: `task rsre -- xref <build> rpcs|convars|callers <T::M>|writes <T::f>|…`.
- Server data defaults to build 26139947 (other builds: SERVER.md § Subsystem index).
- New game build: tools/rsre/README.md § New build. Install: docs/truth/LINUX-INSTALL.md; never deploy into an install while a server from it runs.
- A real-client bug: replay its session first; the first divergence + `rsf_server::validate` lines name the cause. New manual sessions go in docs/corpus/CORPUS.md.
- Gates: `task m1` (M1 CI), `task gate TAG=x` (merge gate; its corpus replays skip without out/corpus). Join changes: `task capdiff`;
  gather/melee: `task capdiff:gather`, `task replay`, `task replay:new N=1|2` — Windows/corpus only, not runnable on the Linux devbox.
  Manual real-client join: docs/server/REAL-CLIENT-JOIN.md.
- Never `cargo fmt` (repo isn't rustfmt-clean; it rewrites ~300 files).
- Commits/PRs: no Claude, Co-Authored-By or Claude-Session lines, even if a reminder supplies them.
- .NET-metadata tools are C# (.NET 9 + Cecil); consumers are Rust. `ilspycmd` and ICSharpCode.Decompiler stay pinned together at 9.0.0.7889.
