# Moving the build pin up to the client (2026-12-12)

Read-only scoping. Nothing in the repo, `out/` or any install was changed; tool runs wrote to a scratchpad
(`rsre --out/--report`, `protoschema --out`, master's `crates/` and `tools/rsre` via `git archive`).
**M** = measured here, **I** = inferred. Steam branch data: `api.steamcmd.net/v1/info/{258550,252490}`, 12-12.

## 1. Facts

### 1.1 The client install is on a build no branch serves

| | Value | Source |
|---|---|---|
| Client app 252490 | buildid **26729616**, public (no BetaKey), Steam update 2026-11-21 12:16 UTC | `C:/Program Files (x86)/Steam/steamapps/appmanifest_252490.acf` |
| Its BuildInfo | Git `release`, ChangeId `127087-51a6460efa9`, 16/11/2026; Unity 6000.3.28x1-1 | `RustClient_Data/resources.assets`, `UnityPlayer.dll` (M) |
| Ever launched? | No. `output_log.txt` is still the 10-29 run of 26140533 (`Protocol: 2635.289.1`, Changeset 168909) | install dir |
| Client branches today | public **27242318** (12-09), last-month **26898638** (11-25), last-last-month **26140533** (10-22) | steamcmd API |
| Server branches today | public **27241826** (12-09), last-month **26921919** (11-25), staging 27344828 (12-12) | steamcmd API |

- 26729616 is a mid-November hotfix build. It is neither `public` nor `last-month`; Steam (AutoUpdateBehavior 0)
  moves it to 27242318 at its next update. **No server build pairs with it exactly**, locally or on any branch.
- `last-last-month` = 26140533 is exactly the client the il2cpp project, state dumps and the fleet's 26139947
  pin already match. It is one Steam beta selection away, until the next monthly patch rotates it out
  (first Thursday = 2027-01-07, I).

### 1.2 Local server builds

| Path | Build | Protocol (`Rust.Protocol`, M) | Notes |
|---|---|---|---|
| `C:/steamcmd` | 25902425 (10-17) | 2634 / save 289 | full install |
| `C:/rust-builds/288-25129933`, `287-24253458`, `24983602` | | 2633 / 288 (288 only read) | Managed-only archives |
| `C:/rust-builds/289-26139947` | 26139947 | **2635 / 289**, persistance 18; Unity 6000.3.15 | Managed + Plugins only: not bootable here |
| `C:/rust-builds/public-27148878`, `rustmapgen-27148878` | 27148878 (12-08) | **2637 / 291**, persistance 20, new `entity_links`; Unity 6000.3.28; Git `131657-f59316`, 04/12/2026 | full installs of another project (MapExplorer / rustmapgen mods in HarmonyMods): do not boot or deploy into them |

### 1.3 Pairing and protocol

- Repo's pairing method: same release = same `BuildInfo.Scm.ChangeId` and same `Protocol: N.S.1`, read from the
  client's log and truth's `manifest.json` (docs/server/REAL-CLIENT-JOIN.md:3-5, FIDELITY-RENDERDOC.md:75-77,
  TRUTH-EXTRACTOR.md:166-187). Steam build ids differ per app (26140533 ↔ 26139947). Since November the
  ChangeId is Git `count-hash`; it can be read offline from `*_Data/resources.assets`.
- Client 26729616 (127087) vs server 27148878 (131657): different releases, one monthly patch apart.
- Protocol: October 2635.289, December 2637.291 (M). November, the installed client: 2636.290 (I: two bumps
  over two patches; unverified because the client has not run). Either is not 2635, and rsf-server kicks any
  other value (`crates/rsf-server/src/conn/handshake.rs:84-116`, `rsf_net::PROTOCOL` = 2635).
- Master has no work toward a newer build: `data/schema/` holds 25675327, 25902425, 26139947; no tracked file,
  branch or commit names 26729616, 27148878, 2636 or 2637 (only untracked research/client/exp-managed-ui.md).

### 1.4 Targets that exist

| Target | Client ↔ server | Reachable | Diff vs pin |
|---|---|---|---|
| **D** December | 27242318 ↔ 27241826 (public) | public until ~01-07, then `last-month` a month, then client-only | measured on 27148878 (same patch, I: hotfixes keep the protocol) |
| N November | 26898638 ↔ 26921919 (last-month) | until ~01-07; server branch then disappears (manifests stay fetchable by gid) | not measured, server not local |
| O October (no move) | 26140533 ↔ 26139947 | client branch until ~01-07 | none |

"Match the current client" can only mean D or N: the client moves either way. D is what Steam installs
unprompted and lives longest. Server public manifests for D: 258551 `5668934842373604701` (Windows),
258552 `6773091159195243897` (Linux), 258554 `8093670651099558413` (content). Client public: 252494
`1515337017073595587`, 252495 `6041390573417998370`.

## 2. What moving up costs (26139947 → 27148878, measured as the proxy for D)

| Measure | Result |
|---|---|
| `rsre diff` | 3,428 methods changed, 6,191 added, 2,504 removed, 1,426 types |
| `rsre ledger 27148878 --since 26139947` on master 0b2b182f7 | 10,743 tags: **1,098 ported methods changed (re-check)**, **207 removed**, 208 unresolved → exit 1, so `porttags lint` / prepush fail until retagged |
| Changed ports by crate | rsf-server 833, rsf-ai 312, rsf-nav 42, rsf-deploy 35, rsf-vehicle 29, rsf-io 29, rsf-npc 10 |
| Hot types | Gen2 LivestockAnimal 116, RustNavMeshAgent 82, BasePlayer 73, BaseEntity 43, PlayerInventory 31; BallistaGun's 42 tags gone |
| `protoschema diff` | 499 → 530 messages, **133 changes**: +32 / −1 messages, 84 fields added, 10 removed, 5 retyped. Not additive |
| Join-path protos touched | ClientReady +characterAppearance, BasePlayer −skinCol/Tex/Mesh −mortarCooldown +appearance/tattoo*, BaseEntity +entityLinks, InputMessage +steer/throttle, PlayerState −fogImages* |
| Unity | 6000.3.15x1 → 6000.3.28x1 |

Reproduce: master's rsre built outside the repo, `snapshot <install> --no-source --out <tmp>` for both
builds, `ledger … --out <tmp> --repo <master crates> --report <tmp>`. The checked-out `tools/rsre/bin` is stale
(10-17 `assemblies.json`) and reports 675 false unresolved.

### 2.1 Steps (tools/rsre/README.md § New build)

| Step | Where | Cost | Who |
|---|---|---|---|
| Install, pinned manifests + oracle reflink clones | devbox (DepotDownloader); Windows copy for tap/sav | 15 min, 6 GB each | fleet main session / user |
| `rsre snapshot` (with source), `rsre layouts`, packets | either | minutes | agent |
| Ledger: re-check 1,098 ports, retag or re-port 207 | devbox lanes | the bulk: about 1 fleet-week (I), livestock / Gen2 nav heaviest | fleet |
| `proto:schema proto:gen`, compile fallout of removed/retyped fields | either | 0.5-1 d | agent |
| `proto:sav`, `task tap` | **Windows only** (pwsh; README:82) | 10 min each + a full install here | agent on this machine |
| `proto:gate`, `capcheck` | either | minutes | agent |
| `task truth` (RsfTruth binds game members: expect compile fixes) | either | 1 min + fixes | agent |
| `m2:sav` ×2 worlds (save 291: file names `.291.`), occlusion grid | devbox | 6 + 8 min | agent |
| `physics:scene`, `bake:all` | **Linux only** (`platforms: [linux]`) | 5 min | agent |
| `task surface`, census session, `data/systems.toml` packets | devbox | census = long bot session | agent |
| Constants: `PROTOCOL`, `SAVE_PROTOCOL`, `config::DEFAULT_*`, Taskfile `PROTO_BUILD`/`MAP` | repo | 26139947 appears in 610 crate files and 237 data files on master | agent, one commit |

### 2.2 What stops being valid

- Everything recorded from vanilla 26139947: 306 `data/regress` entries, 473 `data/vectors` files (vanilla
  pre-state + args), the det entries, botfarm windows, the five real-client corpus sessions.
- Why they cannot replay against new-build data: codecs are one build and the diff is not additive
  (PROTO-PIPELINE.md:104-107, "nothing selects codecs at runtime"); truth sets differ (items, prefabs,
  convars); the 291 world differs; 1,098 ports now follow new vanilla behaviour, so old recorded outcomes
  read as divergences.
- Regenerable unattended on the devbox: botfarm/repro windows, vectors, det runs (scripts and seeds exist),
  then `regress:pin` and fresh ratchet ceilings. Not regenerable without the human: the real-client corpus.
- Precedent: 25675327 → 26139947 took one day on `port/26139947` (2026-10-24) when the proto diff was one
  field. This move is two monthly patches.

### 2.3 Side by side

- Data: yes. `out/<kind>/<build>/`, `data/schema/<build>/`, `data/surface/<build>/`, flags `+rsf.truth`,
  `+rsf.colliders`, `+rsf.building`, `+rsf.map`, `+rsf.save`, env `PROTO_BUILD`, `RUST_SERVER_DIR`, `SERVER_DIR`.
  25675327 data still runs this way (SERVER.md § Subsystem index).
- Code: no. One generated codec set, `PROTOCOL` and `SAVE_PROTOCOL` are consts, each port follows one build.
  rsf-server cannot serve 2637 from master while the fleet stays on 26139947.
- So a second build = a long-lived branch (`port/<build>`, as on 10-24) plus its own `out/*/<build>/`. On this
  Windows machine that disturbs nothing: the fleet's `out/` and vanilla installs are on the devbox.

## 3. What the client work needs

- **The capture pack does not use a vanilla server.** Both sessions start **rsf-server** with the director on
  the 26139947 world and the real client joins it (`tools/fidelity/rdc/vanilla-session.sh:70-73,158-161`,
  `tools/fidelity/state-session.sh:31-33`). So the pack needs our server speaking the client's protocol, with
  codecs, truth and a map of that build. A vanilla install of the matching patch is the data source only.
- It does not need parity: no ledger re-check, regress, corpus, vectors, botfarm or devbox install.

Minimum for captures on a new client build:

| | Item | Size |
|---|---|---|
| a | Matching vanilla server install on Windows (pinned manifests) | 15 min, 6 GB |
| b | Branch `port/<build>`: schema + codecs, `PROTOCOL`/`SAVE_PROTOCOL`, compile fallout; truth; `.map`/`.sav` (291); `rsre snapshot` + `layouts` | 1-2 agent-days |
| c | Real client joins rsf-server and the director runs: join-path fixes two patches deep (appearance, entityLinks, manifest) | 1-2 agent-days, uncertain; needs the user to launch the client per attempt, or `--stand-in` first |
| d | Colliders/building bakes: Linux-only tasks. Unverified whether 26139947's bakes via `+rsf.colliders` suffice for a director-posed player | 0-0.5 d |
| e | Client tooling: copy `GameAssembly.dll` + `global-metadata.dat` to `out/il2cpp/<build>/`, Il2CppInspector, `task il2cpp:setup -- <build>` (~10 min, ~5 GB), `task il2cpp:state:check -- --build <build>`; pass `--build` / `IL2CPP_BUILD` (26140533 is the default in decomp.py, declit.py, trace.py, check.py, gputap.py) | 0.5-1 d |
| f | Re-verify constants read from 26140533 (7 rsf-game files, `data/fidelity/passes.toml`, 2 shader-oracle files); VAs in docs/archive/il2cpp are 26140533's | with the lanes |

Existing `out/state/26140533` dumps and the Ghidra project become other-build references after the move.
rsf-game joining rsf-server needs nothing extra: both use `rsf_net::PROTOCOL` from the same branch.

## 4. Recommended order

1. **Disk first (user).** C: has **4.7 GB free** (M, 12-12). A server install, a client update, an il2cpp
   project or one capture will not fit. Nothing below starts before this.
2. **Pick the target and freeze the client (user), 10 min.** Recommended: D. Let Steam update to 27242318,
   launch once and read `Protocol:` / `Changeset:` from `output_log.txt`, then copy the install (~55 GB) or
   stop updates; after ~01-07 select beta `last-month`. Pin the server manifests from 1.4 the same day.
3. Windows vanilla install of 27241826 by DepotDownloader into a new `C:/rust-builds/<build>` (not the
   MapExplorer dirs). 15 min.
4. Client tooling (3e) and `rsre layouts`. 0.5-1 d, no fleet contact.
5. Thin `port/<build>` branch from master (3b-3d), Windows only, never merged: codecs, consts, data.
   2-4 agent-days until the real client joins. Rehearse with `--stand-in`.
6. Record the pack.
7. **Full re-pin = a fleet event.** It stops 26139947 landings, breaks prepush on 208 tags, voids the regress
   set, vectors and corpus, and needs devbox installs and bakes. About 1-2 fleet-weeks (I). The step-5 branch
   is its seed. Timing is the user's call together with the fleet's owner-session; nothing here should be
   started from a client session.

Fallback that costs no server work, if step 5 stalls: client beta `last-last-month` (26140533) records the
pack against today's master and existing tooling. It expires at the next monthly patch and leaves the pack
two patches behind the live game.

Open: November's protocol number (one client launch settles it); whether December hotfixes after 27148878
changed any schema (re-run `protoschema diff` on the pinned install); Jan patch date.
