# Client fleet plan (2026-12-12)

Question: the server lands ~130 commits a day through parallel fix agents; the graphical client has had one
session since October. What does the server fleet have that the client lacks, and what must be built and
captured so client agents can run unattended?

Read-only study of this checkout (Windows, branch wip/client-animation) and `git log master`. Not checked: the
Linux devbox itself (no access from here); everything about it is quoted from tracked docs.

## 1. How the server fleet works

### 1.1 Where it runs

- Linux devbox, Ryzen 9700X, one 50 GB memory scope (docs/net/LOCKS.md:31, research/speed/build-memory.md:3).
  Main checkout `/srv/agents/work/rustframework`; each agent has a reused slot worktree
  `/srv/agents/work/rf-slot-<name>` with a warm target dir and `out` symlinked to main's
  (docs/net/FIX-AGENT-BRIEF.md:6-9).
- Buildbox, Xeon E-2136: overflow for builds and full A/Bs, 1 remote slot, 20 GB cap, slower (cold replay 505 s
  vs 300 s; LOCKS.md:26-32, commit 1264227fd). It cannot build rsf-game (tools/prepush.sh:168).
- Vanilla: `/srv/agents/work/rust-builds/26139947` from DepotDownloader, anonymous, dedicated server only: "No
  game client, Steam account or root needed" (docs/truth/LINUX-INSTALL.md:3-5). Agents use reflink clones, one
  RustDedicated each (brief:36-37).
- This Windows machine is not part of it: `out/corpus` and `out/botfarm` are absent here, and the corpus is
  "Windows/corpus only, not runnable on the Linux devbox until copied" (docs/corpus/CORPUS.md:50).

### 1.2 The four things that let an agent work alone

| Need | Server implementation | Evidence |
|---|---|---|
| (a) Queue of concrete divergences | `out/det/queue.tsv`, one row = fn + site + scenarios + `next` command, written by the unattended det-loop per landed master. Breadth work: `task port:queue -- --ready` (unported callees ranked by vanilla call census). | brief:15-22, docs/net/replay/DET-LOOP.md:1-49, research/porting-plan.md:24 |
| (b) Cheap deterministic oracle | Three tiers. Function: vectors (vanilla `pre` state + args recorded once by probes, replayed offline against the port; 472 files in `data/vectors/`), stepdiff (first differing statement, C# line beside Rust line), mono-oracle (`Oracle-Proof:` trailer). World: lockstep det replay, bit-identical, 41 `det-*` entries. Session: `replay regress` over 306 pinned windows in `data/regress/`. | docs/net/PROBES.md:204, docs/oracle/STEPDIFF.md:1-27, docs/net/replay/MERGING.md:77-87, fixgate.sh:67-79 |
| (c) Ratcheting gate | Agents never ratchet. `tools/ship.sh` = merge, prepush (clippy, build, porttags lint, tests, vectors vs the merge base's baseline), push. The wave daemon merges queued branches, builds once, runs the full regress with `--update`, commits tighter ceilings, hashes every entry's bytes. A failing branch is dropped and named (`NOT LANDED <branch>: <check>: <files>`); undeclared byte movers land with a `MOVED` report. `data/regress/*.toml` merge through a driver that takes the lower `max_*`. | brief:59-85, MERGING.md:5-36, 46-75, 113-129, porting-plan.md:33 |
| (d) File-disjoint lanes | One agent per system for its whole life; branches from origin/master only, never stacked; engine-free crates per system (rsf-ai, rsf-vehicle, rsf-io, rsf-farm, ...); `porttags select` maps a diff to the entries it reaches. "Never a new ECS component or Resource" removes the shared-registry collision. | porting-plan.md:11, 36; brief:28, 100; REGRESS.md § Selective gate |

Supporting pieces:
- Handover per line, `research/<line>-handover.md` (≤150 lines, path:range → fact), committed with code; 42
  exist. It survives context compaction (brief:104, docs/WORKFLOWS.md:95-100).
- Locks, not luck: `tools/locked.sh build|gate|vanilla`, 4 local build slots + 1 remote, 2 heavy rustc slots,
  2 vanilla slots, a small-gate lane, admission control that refuses a new slot when the build queue is full
  (LOCKS.md:12-25, 76-80).
- Captures are private and installed only inside a wave (WORKFLOWS.md:69-81, MERGING.md:89-111).
- Binaries per master sha in `out/bin/<sha>/`, so bisects and attribution need no rebuild (MERGING.md:131-145).
- Botfarm records bots on staging vanilla and replays windows against ours; it finds interaction bugs last,
  it is not the driver (porting-plan.md:17-19, docs/net/BOTFARM-RUN.md).
- Disk rules: wave needs ≥100 GB free (MERGING.md:122); build/gate prune under 15 GB, stop under 10 GB
  (LOCKS.md:39).

### 1.3 Throughput, measured from `git log master`, 2026-11-21 to 12-12

- 3,864 commits (1,597 merge commits incl. agents merging master into their branch). The brief's 4,053 is the
  same window counted a few hours apart.
- First-parent: 825 commits, 737 branch landings, 88 `regress` ratchet commits. 17 active days: 43 landings a
  day (19-68).
- 399 distinct lanes after stripping the trailing number (`fix-livestock42` → `fix-livestock`). 11-53 lanes
  land per day. 463 lane-days in total: 1.6 landings and about 4.9 non-merge commits per lane-day.
- Long-lived lanes: fix-livestock 49 landings over 8 days, fix-gen2fsm 44 over 9, fix-car-sim 36 over 12.
  Most lanes are one-day, 1-3 landings.
- Cost per landing (research/audit-2026-12-11-throughput.md:20-33): work 37 min median, shipping 129 min;
  the last 24 h measured 7 min of work against 153 min of shipping. A wave is 464 s of cargo + 1,032 s of
  regress (same file:56). 45-73 worktrees share 4+1 build slots: 255 h of build-lock wait in 5 days
  (LOCKS.md:78).

The lesson for the client: the server fleet is bounded by gate and build time, not by agents. A client gate
measured in minutes on a machine nobody else queues for can land more per agent than the server does.

## 2. The client today

Size: rsf-game 201 files, 27.5k lines, 33 shaders; 17 `/// port:` tags in rsf-game + rsf-assets. Client
commits on master: 71 in the nine days to 10-30, then 1-3 on scattered days, mostly server agents touching
shared files. The branch adds 927d9c2d6 (skinning, Animator) and b42516851 (tier-2 session tooling).

### 2.1 Oracles that exist

| Oracle | Compares | Offline? | State |
|---|---|---|---|
| `shader-oracle run/sweep` | vanilla DXBC vs our WGSL on identical inputs, per G-buffer term | yes, install only; `--warp` needs no GPU | works; DEFERRED pass only, no forward/transparent, terrain only in `reference` (tools/shader-oracle/README.md:181-185). Sweep of 10 materials: 3.1 s |
| `shader-oracle reference` + `fidelity passes` | our drawlist rendered with the client's DXBC vs our frame, per pass | yes | works; checks maths and lighting, not geometry or uploads (memory: shader-oracle "never checks a material-value upload") |
| `fidelity statediff` | vanilla object state / GPU uploads vs `rsf-game --dump-state`, by name | yes, once the vanilla dump exists | works; 5 scenes of vanilla dumps survive (2.2) |
| `fidelity drawmatch` | every vanilla draw vs ours: missing, extra, LOD, shader, constants | yes, from an rdc export | works; object mode needs an `allconsts` export (docs/client/FIDELITY.md:197-220). No export on disk |
| `shader-oracle replay --draw` | captured draw: floor, inputs, maths | yes, from an rdc export | works; no export on disk |
| `rsf-game --replay-capture` | our frame from vanilla's captured camera, sky, exposure, grading | yes, from `runtime.json` | works; no run on disk |
| `fidelity compare` | whole-frame ΔE, SSIM, edge F1, pose, FOV, exposure vs vanilla PNGs | yes, once frames exist | works; vanilla frames lost |
| selftest | harness catches FOV, pose, exposure, material perturbations; base twice = pixel-identical | yes | works (FIDELITY.md:95-112): our renders are deterministic |
| anim tests | interpreter, six animal controllers, binding rule census (738 Animators) | yes, install | works (docs/client/ANIMATION.md:73-83); no vanilla pose or Animator-state comparison exists (:95-102) |
| `rsf-game --replay <tap.jsonl>` | vanilla's own entity stream and montage RPCs into our client | yes | `out/tap/26139947/tap.jsonl` survives |
| tests | 117 in rsf-game, 77 in rsf-assets, 47 in fidelity, 19 in shader-oracle | yes | `cargo fid-test` |

Needs the human: any new vanilla value. RenderDoc session (`tools/fidelity/rdc/vanilla-session.sh`), state
session (`tools/fidelity/state-session.sh`, Frida tracer + gputap), window capture. In each the user only
launches RustClient.exe, types `connect`, pastes printed F1 lines and takes hands off; the server's director
drives pose, time and weather (docs/client/FIDELITY-RENDERDOC.md:79-109, STATE-DUMP.md:14-24). A later state
pass is 48 s with no human step while the client stays up.

Not covered by any oracle: Animator state and bone poses, particles, lights, decals, UI, audio, viewmodels,
player models. The tracer has no reader for Animator, ParticleSystem or RectTransform (no match in
`tools/il2cpp/tracer`).

### 2.2 What the 2026-10-30 wipe took, and what is back

The wipe deleted every `out/` entry sorting before `il2cpp` (memory: worktree-out-junction-delete).

| Data | Now (this checkout, 2026-12-12) | Consequence |
|---|---|---|
| `out/fidelity` (~41 GB: run1 vanilla frames, RenderDoc exports of client 26140533, `runtime.json`, reference renders) | absent, not recaptured | no vanilla frame, no per-pass target, no captured draw. `fidelity compare`, `passes` against a capture, `drawmatch`, `replay --draw`, `--replay-capture` have no input |
| `out/corpus` (real-client sessions) | absent | ANIMATION.md:113: no live animal session |
| `out/botfarm`, `out/bench`, `out/oracle` FINDINGS | absent / `out/oracle` re-created 10-29 | regenerable |
| `out/decomp` | rebuilt 2026-11-21 | fine |
| `out/state/26140533/run1..run4`, `clockcheck` (432 JSON: vanilla-objects, vanilla-gpu, gputap-raw, diffs) | survived, dated 10-27..29 | the statediff queue works today: run4's `diff/spawn_square/report.json` has 37,483 findings, `diff-gpu` 2,905 |
| `out/tap/*` (10-18..28), `out/il2cpp/26140533` (Ghidra project, 11-21), `out/truth`, `out/m2-26139947` | survived | entity replay, client decompile and the map work |

Tier 2 has never been captured (FIDELITY.md:38). Nothing vanilla has been captured since 10-29.

### 2.3 Linux

- 03839c1f5 (2026-12-11) adds bevy's `x11` feature on Linux so that prepush's clippy compiles rsf-game. It is
  a compile fix. No doc or commit shows rsf-game running there.
- shader-oracle and fidelity's capture path are Windows-only (D3D11, `cfg(windows)` deps; README.md:5).
- The Linux install is the dedicated server. The client's bundles (about 55 GB, research/12-client-assets.md:24-29)
  are not there, and rsf-assets finds the install through Steam's `libraryfolders.vdf`
  (crates/rsf-assets/src/install.rs:25-51).
- No GPU is mentioned anywhere for the devbox. rsf-game needs `TEXTURE_COMPRESSION_BC`
  (crates/rsf-game/src/app.rs:68), which lavapipe offers, so a software-rendered still under Xvfb is plausible.
  Unverified; a half-day spike (T10).
- The devbox has no spare build capacity (1.3). A client agent there would queue behind server builds.

Verdict: the client fleet belongs on this Windows machine. Linux can take pure data work later (rsf-assets
parsers, anim interpreter tests against a copied `content.bundle`, 4.4 GB), and only after T10.

### 2.4 This machine

- 7800X3D (8 cores), 32 GB RAM (about 49 GB commit), RTX 4070 Ti Super 16 GB.
- `cargo fid` edit rebuild 4.7-10 s; cold 5.5-9 min; a different package set or linker rebuilds Bevy
  (.cargo/config.toml:12-21). One scene: 8.5 s one-shot, 2.4 s in `--watch`; shader edit to numbers 5.5 s
  (docs/client/FIDELITY-RESULTS.md:154-166).
- rsf-game and the reference each peak about 1.9 GB commit; builds fail under about 4 GB free commit. Seven
  server agents once left 7 GB (memory: server-loop-speed).
- RustClient takes 12-15 GB commit plus VRAM: no agent renders or builds at `-j8` while it runs.
- **C: has 22 GB free of 931 GB.** A RenderDoc capture is 2-3 GB, an rsf-game target dir 4-7 GB. Six stale
  `C:/Users/Hexay/rsf-target-*` dirs and `target-capture`, `target-skin`, `target-state` exist. Disk is the
  first blocker.
- Capacity: 4 client agents steadily (each: own seeded target dir, `-j4` builds that last seconds, one render
  at a time), a 5th for tooling that doesn't render. The limit is commit and disk, not CPU. Four concurrent
  rsf-game agents ran on 2026-10-19; what failed was shared files, not hardware (memory:
  parallel-agents-rsf-game).

## 3. Client fleet design

### 3.1 Golden capture pack (the human's one-time work)

Principle from WORKFLOWS.md:71-75: record everything up front. Each launch below is driven by the director;
the user launches, connects, pastes lines and waits. All of it is pinned to client 26140533 / server 26139947.

| # | Session | Records | Makes offline | Human |
|---|---|---|---|---|
| G1 | RenderDoc, world scenes. `vanilla-session.sh --tiers tier1,tier2 --keep-rdc`, export `--draws allconsts --targets main+smaller`. Scene list grown from 5 to about 24: 5 biomes × noon, dawn/dusk/night, underwater, shoreline, forest, 3 monuments, building interior, road, cave | `.rdc`, every draw's constants (pooled), pass targets, `runtime.json`, PNG + pose sidecars | drawmatch object mode, `replay --draw`, `--replay-capture`, per-pass diff incl. post, frame metrics | 1 launch, about 10 min attended, 40 min hands-off |
| G2 | State session on the same scene list (`state-session.sh`, tracer + gputap) | vanilla-objects and vanilla-gpu `state.json` per scene | statediff for every scene (today: 5) | same launch as G3-G5 |
| G3 | Zoo scenes: director spawns each animal, NPC, vehicle and deployable family at pinned spots near the camera and sends each montage RPC; headless rsf-client bots stand in as player models (swing, reload, aim, crouch, swim, mount) | Animator dump (state hash, normalized time, parameters, layer weights) + Transform subtree TRS per subject, several samples per state; RenderDoc stills in the G1 launch | per-clip pose diff: ours evaluated at vanilla's (state, time, params) must give vanilla's bones. Timing-independent | hands-off |
| G4 | Effects: the server runs each effect prefab it can send (list from rsf-server's effect paths) at a pinned spot; samples at fixed delays | live ParticleSystem stats (count, bounds), Light and decal lists, RenderDoc stills at t = 0.1/0.5/1.5 s | particle parameters are bundle data (426 + 11,570 ParticleSystems) and need no capture; this gives the simulated look as statistics | hands-off |
| G5 | UI: prompted keys (Tab, M, crafting, chat, F1; loot panels opened by the server) | UI hierarchy dump (RectTransform rect and anchors, sprite, colour, text, font size) + window PNG per panel | panel layout diff, masked screenshot compare | about 15 min prompted |
| G6 | Viewmodels: the server gives and selects each held-item family; the user attacks, reloads, aims on prompt | Animator + bone dumps of the viewmodel, PNGs | first-person held-item animation | about 15 min prompted |

Two launches (RenderDoc hooks D3D11 and so does gputap: keep them apart). About 2 h of wall time, 40 min of
attention. G2-G6 need the tracer extensions (T5) first; G1 needs only T0 and T4 and can run on day 2.

Replayable forever:
- Keep the `.rdc` files and the raw gputap captures, not just exports: today the session deletes `.rdc` after
  export, and a deduped export cannot become an all-draws one (FIDELITY.md:216-220).
- Store the pack outside the repo and outside any `out` junction (`RSF_GOLDEN=<dir>`, read-only ACL), with a
  `manifest.json` of file hashes, client build, protocol, scene files and the server log. A second copy on
  another disk. The wipe had no backup.
- Budget about 80-100 GB (24 scenes × 2 tiers × 2-3 GB before compression). It does not fit on C: today.
- Pin the client build: Steam updates the client, and codecs, shader blobs and layouts are build-pinned
  (CLAUDE.md § Rules). Keep a copy of the 26140533 install's `Bundles` + `RustClient_Data` (about 55 GB) or
  disable updates for app 252490; otherwise the pack and the install drift apart and bytecode identification
  stops matching.
- Rehearse each session with `--stand-in` (rsf-game in the client's place, FIDELITY-RENDERDOC.md:102) so the
  human run cannot fail on tooling.

### 3.2 Queues and oracles per lane

Every row is offline after the pack. "Today" = usable before any capture.

| Lane | Owns | Queue | Oracle | Today? |
|---|---|---|---|---|
| A materials | `material/`, `rust_surface*.wesl` | per shader family: sweep term errors; materials on the fallback family, weighted by draw count (521 shaders, 9,242 materials) | shader-oracle sweep; `replay --draw` maths (G1) | yes |
| B world draws | `prefab/`, `spawn.rs`, `lod/`, `world/` | drawmatch missing / extra / wrong LOD, biggest geometry first; prefab census: unhandled component types (ConditionalModel, RandomStaticPrefab, impostors) | drawmatch object mode (G1); census from the install | census yes, drawmatch after G1 |
| C sky, clouds, fog | `sky/`, `lighting/` (not post) | statediff findings under TOD, cloud, fog, ambient names | statediff (G2) | yes, 5 scenes |
| D terrain, grass | `terrain/`, `grass/` | statediff findings; per-pass G-buffer diff of terrain-only renders | statediff, `fidelity passes` vs reference | yes |
| E water | `water/` | statediff `_Water_*`, ocean material props; underwater and shoreline scene metrics | statediff, passes (G1) | partly |
| F post stack | new `post/`, `rust_post.wgsl` | the pass list in research/client/post-stack.md:36-48, one row per pass | tier-2 pass targets (G1), post shaders through shader-oracle (T7) | no: G1 tier 2 |
| G renderer | `rrp/`, `probe/` | pass-level diffs: shadows, contact shadows, SSAO inputs, transparent and refractive passes | `fidelity passes` vs G1 | one agent only (memory note) |
| H animation | rsf-assets `anim/`, rsf-game `anim/` | per controller state: pose error at vanilla's samples; 35 controllers, humanoid clips (stage D), write-defaults, damping | posediff (G3); interpreter tests | tests yes |
| I characters | new `character/` | player model, clothing, held entity third person: per bot-pose pose diff + drawmatch on zoo scenes | G3 | no |
| J effects | new `fx/` (particles, decals, lights) | effect prefabs ranked by how often the server sends them; per module: decoded or not, simulated or not | module decode tests (install); count/bounds/colour stats (G4) | decode yes |
| K audio | new `audio/` | SoundDefinitions referenced by effects and entities, ranked the same way | bundle data (11,289 clips) + AudioSource list from the tracer; no pixel gate | yes, data only |
| L UI | `hud.rs`, `play/` UI | panel checklist: inventory, crafting, map, vitals, chat, death screen, loot panels | uidiff + masked PNG compare (G5) | no |
| M gameplay | `play/`, `player/`, `autopilot/` | actions the server accepts from a real client that ours cannot send (README "Not done": ranged weapons, chat, respawn) | rsf-server itself: autopilot scripts, AntiHack trace, `task replay` | yes |
| N tooling | `tools/fidelity`, `tools/shader-oracle`, `tools/il2cpp` | section 3.5 | selftests | yes |

Start with A, B, C+D, H and N: five lanes that have queue and oracle before the human does anything. F, G, E
follow G1; I, J, L follow the second launch. Vehicles' visuals (wheels, module sockets) come out of B and H.

### 3.3 Gate

The server's rule carries over: agents never ratchet; one gate run decides.

`task client:gate` (to build, T1), target under 5 minutes warm on this machine:
1. `cargo fid`, `cargo fid-clippy`, `cargo fid-test`; shader-id uniqueness test (3.4).
2. Render the scene set offline (`--map`, entities from `--replay <tap>`), pinned clock: 24 scenes at 2.4 s
   in one `--watch`-style process.
3. Per scene, compare against `data/fidelity/ratchet/<scene>.toml` (checked in, numbers only):
   - frame metrics vs the golden PNG: `de_mean`, `ssim`, `edge_f1`, `exposure_ev` may not get worse past a
     noise margin (measure the margin first: base vs base2 is pixel-identical on one adapter);
   - statediff open findings may not rise; drawmatch missing and extra index totals may not rise;
   - per pass: SSIM and bias ceilings from `fidelity passes`.
4. shader-oracle sweep per family: max and p99 per term may not rise. posediff per controller likewise.
5. A branch that improves a number lands; the gate then tightens the toml (`--update` by the gate only) and
   commits the ratchet, as `regress` commits do on master. A deliberate trade needs a `Fidelity-Accept:
   <scene>.<metric>: <reason>` trailer. The tomls merge through the same lower-ceiling driver as
   `data/regress` (MERGING.md:7-12).

Selective runs for agents: a diff under `material/` runs the sweep and 3 scenes; the full set runs in the gate.

Landing path. Fixgate's package set has no client crate (tools/fixgate.sh:13), so a client-only branch would
pay a 25-minute server wave that checks nothing of it. Add a path class like `tools/docs-only.sh`:
`crates/rsf-game`, `tools/fidelity`, `tools/shader-oracle`, `tools/il2cpp`, `data/fidelity`, `docs/client`,
`research/client` = client-only, judged by the Windows client gate, merged into an integration branch
`client` that main folds into master daily. rsf-assets is not client-only: rsf-physics bakes depend on it
(commit 76bc3c7cc), so a branch touching it takes the normal wave.

### 3.4 Where lanes collide, and the fix made before the fleet starts

| Shared point | Evidence | Fix (one scaffolding commit, T8) |
|---|---|---|
| Plugin registration | `app.rs:196-201` one tuple, `app.rs:109-116` shader inserts | each lane gets a `LanePlugin` stub in its own dir, registered once now; lanes never edit `app.rs` |
| Shader handle UUIDs | 33 handle sites in 12 files; two agents picked the same UUID on 10-19 and one module silently replaced the other | `shader_ids.rs`: one table with a range per lane, plus a unit test that fails on a duplicate |
| Prefab spawning | `spawn.rs` decides what each component becomes | a component-handler registry: particles, lights, decals, audio sources, animators register from their own files |
| CLI flags | `main.rs` (307 lines), `cli.rs` | per-lane argument structs, flattened |
| Cargo features and bevy features | adding `bevy_audio` rebuilds Bevy for everyone (9 min) | add every bevy feature the lanes will need, and a default-off cargo feature per new lane, up front |
| Shared shaders | `rust_surface.wesl`, `rrp_*.wesl`, `rust_sky.wesl` | owner lane only (A, G, C); a runtime WESL edit is naga-checked by the gate |
| State dump names | `fidelity_mode/statedump/names/` | one file per section per lane |
| Loader | `load/` (new asset kinds) | lane N owns it; others request a kind |
| Material family table | `material/family.rs`, `gpu.rs` | lane A only; sub-agents per family only after it is split |
| Renders and RustClient | 16 GB VRAM, commit | no lock (user rejected a render lock, 2026-10-25): a preflight that refuses under 4 GB free commit, and a STOP file while a capture session runs |

Worktrees: a client worktree gets its own real `out/` and reads the pack through `RSF_GOLDEN`; never an `out`
junction. Slots are reused, never removed, as on the devbox (brief:6-9). Target dirs: `sh tools/seed-target.sh
iter <dir>` (hard links, seconds), one per slot, deleted when a slot retires.

### 3.5 Tooling to build first, in order

| # | Tool | Size | Unblocks |
|---|---|---|---|
| T0 | Disk and safety: clear stale target dirs (user's call), place the pack on a disk with ≥150 GB, backup copy, `RSF_GOLDEN`, Windows `worktree-add` without junctions | 0.5 d | everything |
| T1 | `task client:gate` + `data/fidelity/ratchet/*.toml` + merge driver entry; one multi-scene render process | 1 d | landing without a human |
| T2 | Queue writer → `out/client/queue.tsv` (lane, key, score, `next` command) from statediff, drawmatch, sweep, census reports | 1 d | agents pick work alone |
| T3 | Prefab and component census from the install + truth prefab list, weighted by instances in the map and tap; batch prefab renderer (`--prefab-batch`, one process, PNG + stats each) | 1 d | lanes B, J, K queues |
| T4 | Session hardening: `--keep-rdc`, `allconsts`, the 24-scene list, zoo and effect director scenes, bot puppets, pack manifest, stand-in rehearsal | 1.5 d | G1 |
| T5 | Tracer readers: Animator + Transform subtree, ParticleSystem stats, Light and decal lists, UI hierarchy, AudioSource list; `il2cpp:state:check` rows | 2 d | G3-G6 |
| T6 | Our side: `--dump-pose`, `--dump-ui`; `fidelity posediff`, `uidiff` on the statediff schema | 1 d | lanes H, I, L |
| T7 | shader-oracle: forward and transparent passes, post shaders from `resources.assets`, `sweep --all --json` | 1.5 d | lanes F, J, A's queue |
| T8 | Scaffolding commit (3.4) | 0.5 d | parallel lanes |
| T9 | `docs/client/CLIENT-AGENT-BRIEF.md`, client-only path class, client wave script | 0.5 d | fleet rules |
| T10 | Linux spike: Xvfb + lavapipe render of one fidelity scene, bundle copy | 0.5 d | optional extra capacity |

T1, T2, T8 and T9 are the minimum for a fleet on today's data (statediff, sweep, census, tests).

## 4. First week

| Day | Built | Human | Fleet |
|---|---|---|---|
| 1 | Land wip/client-animation after its merge. T0. T8 scaffolding. T1 gate on the 5 surviving statediff scenes + sweep + tests | 15 min: approve deleting stale target dirs, name the disk for the pack | 2 tooling agents |
| 2 | T2 queue writer. T9 brief. T4 session hardening, stand-in rehearsal | 5 min: check the rehearsal summary | fleet starts in the evening: lanes A (materials), C+D (statediff), N |
| 3 | T3 census. T5 tracer readers begin | G1: RenderDoc launch, 10 min attended + 40 min hands-off | 4 agents: A, B (census), C+D, H (interpreter tests) |
| 4 | Gate gains frame metrics, drawmatch and per-pass ratchets from G1. T7 | none | 4 agents + N; lanes F (post) and G (renderer) open on G1 data |
| 5 | T5 done, T6. Rehearse the second launch | second launch, G2-G6: 30 min attended + 60 min hands-off | 4 agents |
| 6 | posediff and uidiff in the gate; queues for H, I, J, L | none | rotate: A, B, F, H/I, plus J or L as lanes empty |
| 7 | T10 spike; first throughput audit from the gate log (landings per lane-day, gate minutes, queue length) | 10 min: read the audit, pick the next lanes | steady state: 4 rendering agents + 1 tooling |

Human total: about 2 h of attention in the week, in two capture sittings.

## 5. Risks and open points

- Disk. 22 GB free cannot hold one capture session. Nothing starts before T0.
- The pack is build-pinned. A forced client update before the install is copied makes G1 unrepeatable on the
  same bytes.
- Frame metrics against a real client carry pose and clock lag (memory: state-run-iteration). Use
  `--replay-capture` values for the gate's renders, as `state_match.py` does for state, or the ratchet will
  move with noise.
- Particle simulation and anything seeded per launch can only be gated statistically. Keep those out of the
  hard gate; use counts and bounds.
- The Animator dump samples a running client: compare at vanilla's own (state, normalized time), never at
  wall time.
- 37k statediff findings per scene are mostly names only one side has. The queue writer must group by owner
  (material, global prefix) or agents will chase rows one at a time.
- Unverified here: devbox GPU, lavapipe viability, VRAM per rsf-game instance, and the exact size of an
  `allconsts` export.
