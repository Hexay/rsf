# rsf-game

The graphical client (Bevy 0.20, matching rsf-server's `bevy_ecs`). It maps the player's own Rust
client install (Steam app 252490) at runtime through `rsf-assets` and draws prefabs with stock
`bevy_pbr` plus our material extension: one prefab (viewer), or the entities of a server stream
(recorded tap capture or a live local join), on a `.map`'s terrain and world. Design and order:
`docs/design/CLIENT.md` (this is step 7).

Not a default workspace member: build it with `-p rsf-game`. Bevy's first release build is
long; run it in the background.

## Run

```
cargo run -p rsf-game --release -- [--prefab <path>]        # window + fly camera (default: wooden box)
cargo run -p rsf-game --release -- --list oxum               # catalog paths containing a substring
cargo run -p rsf-game --release -- --prefab <path> --tree    # hierarchy, LOD components, nested prefabs
cargo run -p rsf-game --release -- --prefab <path> --screenshot out/client/x.png
cargo run -p rsf-game --release -- --replay out/tap/<capture>/tap.jsonl [--replay-speed 1]
cargo run -p rsf-game --release -- --connect 127.0.0.1:<port> [--auth dev|steam]
```

- `--screenshot <png>`: once everything is loaded (and streamed), renders `--frames` (default 90)
  more frames and at least 4 s, saves the window (1280x720), prints the perf line, exits.
- View: `--yaw`, `--pitch`, `--zoom`, `--aim` frame the viewed prefab's bounds; `--distance <m>`
  fixes the eye distance (with a stream: orbit distance around the recorded player; without it,
  first person); `--fov <deg>` vertical FOV (default 75, Rust's `graphics.fov`).
- `--lod-bias <f>` scales every LOD distance (`graphics.lodbias`; default 1).
- `--all` draws everything: no LOD components, inactive GameObjects and disabled renderers too.
  `--no-nested` skips nested prefabs.
- Streaming: `--start-dim <px>` (default 256) caps every texture's first upload, `--vram-mb <n>`
  (default 1024) is the texture budget, `--no-stream` loads full chains.
- `--placeholder`, `--vertex-colors`, `--material-report`, `--bundles <dir>`: as in step 5.
- Camera: right mouse (or M) grabs the cursor, WASD/QE move, Shift runs, scroll sets speed.
- The perf line: first frame, initial load (everything at its start size), fully loaded
  (streaming settled), resident texture + mesh MB, frame time mean/p50/p95 after loading.

## Loading (`assets`, `load/`)

- `AssetDb` leaks the mmap'd `Library`, its `Resolver` and the catalog for the process lifetime,
  so every thread borrows them as `'static`.
- One loader thread owns the caches (`load::state`): walking a prefab names each mesh, material
  and texture once and reserves its Bevy handle immediately. Mesh conversion and texture decode
  run as rayon tasks (`load::jobs`); results come back over a channel and `load::receive` moves
  them into `Assets` (96 MB per frame). Entities spawn as soon as a definition exists; meshes and
  textures pop in as they finish.
- `stream`: every texture first loads capped at `--start-dim` (skipped crunch levels are never
  decoded, `rsf_assets::upload::texture2d_mips`). Every 0.25 s each texture's need is the largest
  projected size (pixels x 2) of a visible draw using it; it is re-decoded to the level covering
  that, and over budget the least-needed textures drop levels. Materials using a replaced image
  are touched so their bind groups pick it up.

## Prefabs (`prefab/`, `spawn`, `lod`)

1. `prefab::walk` builds a shared `PrefabDef`: GameObject -> Transform tree with the typed
   decoders, one draw per MeshFilter + MeshRenderer submesh, and the LOD / nested components
   (`rsf_assets::lod`; how they are encoded: its module docs).
2. `prefab::lods` resolves components to node/draw targets: RendererLOD/TreeLOD renderers,
   MeshLOD per-state meshes (extra draws on the same node), MeshCull, GameObjectLOD, Unity
   LODGroup, and LODMasterMesh (HLOD: replacement renderer past its distance, children off).
   Renderers no component claims: disabled ones are skipped, and a `*LOD<n>` (n > 0) name is the
   fallback skip.
3. `spawn`: anything that wants a prefab is an entity with `PendingPrefab`; once its definition
   arrives the nodes spawn under it, LOD components on anchor children, nested prefabs (TreeEntity
   and BushEntity models) as further pending children with a path-chain cycle guard.
4. `lod::select_lods` measures camera distance per component (`DistanceMode`, divided by the LOD
   bias), LODGroups by Unity's screen-relative height; HLOD masters run first.
   Assumption: the bias applies to Rust's components as to Unity's (client code is IL2CPP).
- Shadows-only renderers render to layer 1, which only the sun sees: shadow casters without
  camera draws. MeshLOD `disableShadows` states and Off renderers get `NotShadowCaster`.

## Entity stream (`net/`)

- `rsf-client`'s `ClientOptions::packet_tap` copies every decoded server packet to a channel;
  `--replay` decodes a tap capture's server -> client packets for one connection (a real client
  before the RustRelay fake spectator) instead. Both feed `rsf_client::EntityCache`.
- Each network entity becomes a `PendingPrefab` at its position (`convert::euler_degrees` for the
  Euler rotation), named by its prefab id through `manifest.asset`'s pooled strings
  (`Catalog::pool_path`). StringPool ids hash the path, so captures from older server builds
  resolve as long as the path still exists. Players get a capsule marker (skinned meshes are not
  drawn yet), unresolved ids a cube. Without `--map`, a grey plane stands in for terrain.

Coordinates: Unity is left-handed, Bevy right-handed. Every conversion lives in
`src/convert.rs` (module docs give the rules, tests check them).

## Materials (`src/material/`, step 5)

Each Unity material is read with its shader's metadata (`rsf_assets::shader`) and mapped by
shader family onto a Bevy-free `Surface`; `Props` records every property/keyword a mapping
consumes. `gpu`/`ext` turn a `Surface` into `ExtendedMaterial<StandardMaterial, RustSurface>`:
Bevy keeps tint x albedo (+ `_MainTex_ST` as `uv_transform`), alpha mode and culling; our WESL
(`assets/shaders/rust_surface*.wesl`, embedded as `rsf_game::*` modules) does the rest.
Textures are decoded by `load::jobs` (`rsf_assets::upload`: BC passed through, crunch unpacked to
BC1/BC3, normal maps to RG8; `texture::to_image` sets format, sRGB, mips and Unity's sampler).
The app requires `TEXTURE_COMPRESSION_BC` and panics at startup without it.

| family (module) | shaders | mapped |
|---|---|---|
| Standard (`standard`) | Rust/Standard, (Specular setup), Cloth, Wind, Decal, ... | albedo/tint, scaled normal, metallic = map.r x `_Metallic`, smoothness = map.a x `_Glossiness`; specular setup: F0 = map.rgb x `_SpecColor`, metallic 0 + per-channel reflectance and Unity's diffuse energy loss; occlusion (g, UV0/1); emission (map, HDR colour, mask on main-tiled UV0, UV set, fresnel `min((N.V or 1-N.V)^p, 1)`); detail layer at k = mask.g x `_DetailColor`.a (MULX2, or LERP per `_DetailBlendFlags` term; tint, normal, overlay metallic/smoothness, occlusion); vertex colour/alpha to albedo or AO; reflection occlusion + horizon fade; alpha from keywords or pass blend state; cull from `[_Cull]`/`_DoubleSided` |
| Blend 4-Way / Blend Layer / Terrain Blend (`blend`) | Rust/Standard Blend ... | base as above + up to 3 layers on vertex R/G/B (Blend Layer: always one, vertex A or R, weight x `_DetailColor`.a, base occlusion override); w = min(\|v x mask.g x (factor+1)\|^falloff, 1), no mask = no layer; maps tile by the albedo slot's `_ST`; metal-gloss map replaces the sliders; 4-way `_AlbedoTintMask`; UV sets 0-3 (UV2/UV3 via `material/vertex.rs` + `rust_surface_io.wesl`); Terrain Blend: base + detail + secondary detail, melded onto the terrain under it (`material/terrain_layer.rs`, `rust_terrain_splat.wesl`; docs/client/FIDELITY.md § Terrain Blend and colour uploads) |
| Foliage (`foliage`) | Core/Foliage, Core/Foliage Billboard | albedo = map x `LinearToGammaSpace(_BaseColor)` (uniform taken unlinearised, `base_color_multiplier`), clip (`_OpacityMaskClip`), scaled normal, smoothness = 1 - `_Roughness` x translucency.a, F0 = 0.08 x `_Specular` (reflectance sqrt(`_Specular`/2)), vertex-alpha occlusion, translucency = map.rgb x `_Translucency` driving Bevy's diffuse transmission |
| fallback (`fallback`) | everything else | first declared albedo/normal/tint slot, cutout/transparent by keywords, pass state, queue or RenderType, emission; logged once per shader |

- `--material-report` maps every material in the install (no textures) and prints per family:
  materials, % fully mapped (every active property and enabled keyword consumed; values under a
  switched-off feature count as inert, `family::disabled_prefixes`), unconsumed by frequency.
- `--tree` prints each material's family and unconsumed inputs.
- Sky and lighting (`sky/`, `lighting/`, `rust_sky.wesl`, `rust_post.wgsl`): TOD_Sky's sun/moon
  at the data's latitude/longitude, gradients, scattering dome, flat ambient, sky reflections and
  the Rust Render Pipeline's auto exposure + grading + Hable curve, driven by EnvSync time and
  replicated `weather.*`; `--time <hours>` fixes the hour offline. `docs/client/SKY.md`.
- Lighting (`rrp/`, default): opaque surfaces, grass and terrain write Rust's G-buffer and our
  port of RRP's deferred indirect + directional lighting lights them, with RRP's sun cascades and
  PCSS (`rrp/cascades.rs`, `rrp/shadow.rs`, `rrp_shadow.wesl`; bevy renders the casters into our
  cascades with vanilla's caster bias, `rrp/caster.rs`, culled per cascade in
  `rrp/caster_cull.rs`); `--lighting pbr` is the bevy_pbr forward path for A/B, `--no-sun-shadows`
  / `--terrain-forward` are for reference comparisons. `docs/client/FIDELITY.md` § RRP deferred
  path, § RRP shadows.
- `--gpu-timings`: wgpu timestamp queries per render span (Bevy's render diagnostics) and the
  sun's casters per cascade, printed on each offline fidelity scene line (`gpu_timings.rs`).
- Fidelity mode freezes `Time<Virtual>` (waves, foam, grass wind) so repeated renders match.
- Standard, Blend Layer, Blend 4-Way and Foliage surfaces are checked against the client's
  compiled shaders with `tools/shader-oracle` (`sweep`, per G-buffer term; it splices
  `rust_surface.wesl` from `var uv0` to the `// end of surface` line). 4-Way detail: weight
  `_DetailLayer_Blend*`, mask on the detail UV under `_DetailMask_ST`, after the layers without
  its normal unless `_DetailApplyBeforeBlendLayers`. Known gaps: `_DETAIL_MATGLOSSMAP`, detail UV
  sets 2-3, Blend Layer tint map/set colour and world-XZ, AddLowFreq (unverified).
- Left for custom pipelines: terrain meld (`_TerrainLayer*`), secondary detail, particle/snow
  layer (`_ParticleLayer*`), biome tint, wetness, deferred decals (`_DecalLayer*`), wind and
  billboard rotation, transmission/SSS/anisotropy/microfiber material types, emission blink and
  scroll, refraction shaders, render-queue ordering among transparents.

## Terrain and world (`terrain/`, `world/`, step 7)

```
cargo run -p rsf-game --release -- --map out/m2/proceduralmap.1000.12345.289.map [--eye x,z|x,y,z] [--look ...]
cargo run -p rsf-game --release -- --map <file.map> --replay out/tap/m2-vanilla/tap.jsonl
cargo run -p rsf-game --release -- --map <file.map> --replay <tap.jsonl> --placement-check
```

- `--eye`/`--look` are Unity world coordinates; `x,z` puts the point on the ground (eye 1.8 m
  up). `--world-radius <m>` (default 600) streams map prefabs; `--no-world` skips them.
- Heights (`terrain::heights`): the "terrain" layer (what the client's TerrainData and collider
  use; "height" is the server's HeightMap, byte-identical at size 1000), `i16 / 32766 * 1000 -
  500`, origin at the map centre, rows south to north; conventions as rsf-physics.
- Mesh (`mesh`, `lod`): quadtree over the 2^n height cells, 32x32-quad patches, a node splits
  closer than 2.5 node widths (x `--lod-bias`). Skirts on every patch edge, deep enough for
  neighbours two levels coarser. Normals come from the full-resolution grid.
- Layers (`splat`): two RGBA8 control maps (splats 0-3, 4-7), biome RGBA8 (Arid, Temperate,
  Tundra, Arctic; Jungle = the rest), alpha map as the base texture under `AlphaMode::Mask` so
  holes also cut the prepass and shadows.
- Material (`material`, `config`, `arrays`, `assets/shaders/rust_terrain.wesl`):
  `terrain4.asset` (TerrainConfig, found by container path) gives per-splat tiling and per-biome
  colour/overlay; its `Terrain.v3` material gives `_LayerN_Factor/Falloff/Smoothness` and the
  fallback layer. Arrays: quality 0 (2048 px, 8 slices, BC3 sRGB), uploaded as-is: albedo rgb +
  normal x in a; normal array r gloss, g height, b occlusion, a normal y. Blend semantics
  (UV mix, per-layer metallic/F0, the map normal texture from rsf-physics
  `terrain::normal_texture`) are in the shader's header; checked against `Terrain.v3`'s DXBC by
  `shader-oracle reference` (docs/client/FIDELITY.md § Terrain and post in the reference).
- World prefabs (`world::prefabs`): map prefab ids resolve through `manifest.asset` like network
  ids and spawn as `PendingPrefab` with `RootPose::Replace` (the map's scale replaces the root's).
- Paths (`world::water`): river ribbons at node height, road ribbons draped on the terrain mesh.
  Placeholder materials.
- Ocean (`water/`, `assets/shaders/rust_ocean*.wesl`), from the install, read on a rayon thread
  (`water::data`): the `BuildPlayer-Procedural Map` scene's `WaterSystem` names the `Ocean`
  material (`Nature/Water/Ocean`) and `ocean_settings` (octave scales 780/73/8 m, shore/depth
  attenuation, one `OceanSpectrumSettings` per Beaufort 0/5/10 with the mainland colours).
  Beaufort = 1 (Clear preset's `OceanScale`), blended between the steps; colours linearised.
  - Waves (`sim`, `field`): `RustClient_Data/StreamingAssets/ocean_settings.physicsdata.dat`
    (3 spectra x 72 frames x 256² `i16x3`, 4 Hz, 18 s loop) blended per frame on the CPU into
    two Rgba16Float layers (displacement + Jacobian, slopes). Layer 1 stands in for vanilla's
    runtime-FFT octave 1 (the baked field shrunk to 73 m, time x sqrt(780/73)). `OceanSim::raw_height`
    + `sim::attenuation` give vanilla's CPU water height (nothing consumes it yet).
  - Shore (`shore`): vanilla's shore vector map rebuilt from the heights (signed distance to the
    waterline, blur, Sobel direction) drives the shore breakers and the deep-water fade.
  - Mesh (`grid`): one 320² sinh-spaced grid (0.5 m at the eye, 20 km out), re-centred on the
    camera each frame; no frustum culling.
  - Shading = the medium-quality, reflections-off variant: octave 0+1 displacement and slopes,
    detail normals, Unity BRDF diffuse + sky reflection from the camera's environment map (so it
    follows the sky module), fold/shore/edge foam with the stochastic foam texture, alpha fade by
    water depth from the terrain height map. Mainland colour alpha is 1, so vanilla's refracted
    water body never shows; refraction, caustics, SSR/planar reflections, underwater, rivers/lakes
    (`Nature/Water/River`, `Lake`) and the octave-1/2 FFT spectra are not ported.
- `--placement-check`: replays the capture without a window and prints entity y minus terrain y
  per prefab group, for the rendered mesh and the server's bilinear height map.
- Grass, flowers, splat rocks (`grass/`, `assets/shaders/rust_grass.wesl`): the procedural map
  scene's 142 `FoliagePlacement`s, placed by a CPU port of the client's placement kernel per 1 m
  cell in 16 m chunks around the camera, drawn instanced (transparent phase, alpha-tested, no
  shadows cast, as vanilla's default). `--grass-distance <m>` (default 50) is where the density
  fade ends; `--no-grass` turns it off. Data, rules and assumptions: `docs/client/GRASS.md`.

## Join a server (G1: `net/live`, `join`, `mapfind`, `physics`, `player/`, `hud`, `autopilot/`)

Loopback only (rsf-client refuses anything else). Build once: `cargo build -p rsf-game --release`
(long; background it). Run from the repo root (relative `out/` paths).

**Our server (dev auth).** In one shell:

```
cargo run -p rsf-server --release -- +rsf.map out/m2/proceduralmap.1000.12345.289.map \
    +rsf.save out/m2/proceduralmap.1000.12345.289.sav +server.ip 127.0.0.1 +server.port 28015 \
    +moderatorid 76561197960265728 +rsf.auth dev
```

then `cargo run -p rsf-game --release -- --connect 127.0.0.1:28015 --auth dev`.

**Local vanilla (Steam ticket).** Steam running and logged in (the account must own Rust); the
server started with `+server.encryption 0` (`-insecure` also works) on loopback; then
`cargo run -p rsf-game --release -- --connect 127.0.0.1:<port> --auth steam` (`--auth` defaults to
`steam`). An online vanilla server applies the live manifest's client version gate; rsf-client
already sends a passing changeset.

- Map: chosen from the server's `Approved` (size, seed, level URL): `proceduralmap.<size>.<seed>.289.map`
  (or the URL's file name) in `out/m2`, `out/maps`, `out/physics/*`, the client's `Rust/maps`
  cache (`…289_<hash>_<n>.map` variants too), `C:\steamcmd\server\*`, `C:\rust-builds\*\server\*`
  and Steam's `rust_dedicated\server\*`; exact names first, then the newest. Not found: the error
  names the file and every directory searched. `--map <file>` overrides. The server's checksum is
  printed but not verified.
- Collision: `--colliders <bin>` (default `out/physics/25675327/colliders.bin`, `task physics:bake`;
  `none` or a missing file = terrain only) baked for map 1000/12345; another map gets the terrain
  plus whatever of its prefabs the bake holds. Network entities with baked colliders (ores, trees,
  crates) are added as dynamic colliders while they are in view.
- Controls: click to grab the mouse, Esc releases; WASD, Shift sprint, Ctrl crouch, Space jump;
  F1 fly/debug camera (the player stands still and keeps ticking; right mouse/M grabs, WASD/QE);
  F2 our networked body (orange wire capsule; green cross = prediction). Actions: below.
- HUD: predicted position, grounded/airborne, speed, view, the server's position and echo rate,
  error vs the server (raw and lag-compensated), ticks sent, corrections. No ping: rsf-raknet's
  driver handle does not expose its RTT.
- `--autopilot <script>` (`autopilot/script.rs` lists the commands) drives the player and takes
  screenshots into `--shot-dir` (default `out/client`); `--track-log <csv>` writes prediction vs
  server at 10 Hz. Scripts: `tests/autopilot/g1.txt` (server `+rsf.spawn 30,45`: square,
  sprint, crouch, jumps, walls) and `g1-hill.txt` (`+rsf.spawn 20,12`: steep slopes, a second
  player via `rsf-client join … --auth dev --userid 76561197960265999 --idle 240`). The summary
  line `server corrections 0` is the AntiHack check.

How it moves (vanilla's model: the client is movement-authoritative, AntiHack judges):

- `player::movement` predicts at frame rate in Unity space: speeds walk 2.8 / sprint 5.5 / duck
  1.7 m/s (AntiHack's), gravity 24.5 m/s², 1.2 m jump (client PlayerWalkMovement is IL2CPP; values
  chosen inside the flyhack budget), a 0.4 m capsule sliding along sphere sweeps whose lowest
  sphere contains AntiHack's noclip sphere (r 0.34 at feet + 0.6), feet resting on a 0.4 m
  sphere (they hover on slopes as a resting capsule's do), ground snap 0.5 m down / 0.2 m step up,
  walkable to 50°; a step that would end with the noclip sphere in geometry is refused. `player::antihack_tests` replays this through rsf-antihack (synthetic slopes;
  `--ignored real_map` over map 1000/12345 and its colliders).
- The session ticks the latest pose at 32 Hz (`player.tickrate_cl`): position, eye = feet + 1.5
  (- 0.6 x ducking), aim angles, `ModelState` flags (OnGround/Ducked/Jumped/Sprinting) and ducking.
- Waking and respawn: our player spawns asleep; the session presses JUMP and the prediction starts
  from the server's position once the Sleeping flag clears. `ForcePositionTo*` replaces the
  prediction; until the game has applied it, ticks carry the forced position.
- Other players are capsules interpolated over the measured update interval.

Troubleshooting:

- `no cached map …`: join once with the real client (it caches the map), copy the server's
  `server/<identity>/proceduralmap….map` into `out/maps`, or pass `--map`.
- `Steam…` errors on `--auth steam`: Steam not running/logged in; against our server use `--auth dev`.
- `server encryption 1 unsupported`: start vanilla with `+server.encryption 0`.
- Stuck "asleep": the server never cleared Sleeping; see the server log for the tick/EndSleeping.
- Repeated "server corrected us" warnings (they name the nearest network entity): AntiHack
  rejected moves, usually a collider the client lacks or sizes differently (an older/newer bake;
  trees and bushes carry a decor scale that is not networked). Check `--colliders` and the
  server's AntiHack log (`RUST_LOG=info,rsf_server::validate=debug` on ours: collider and path).
- Our server and a vanilla one both default to UDP 28015: give ours another `+server.port`.
- `0xc0000409` / os error 1455 while building: the machine's commit limit; close something.

## Actions (`play/`)

Everything goes out as an `rsf_client::Action`, applied inside the session's tick closure (an
Attack's PlayerAttack follows the tick carrying FIRE_PRIMARY).

- 1-6 hold a belt slot (again: holster); left mouse (held, cursor grabbed) swings the held melee
  tool; E picks up / opens what the crosshair is on (within 3 m); Tab inventory panel; ` console.
- Items (`items`): `rsf_assets::items` from the install on a thread (~0.15 s); names show as
  `#itemid` until then. Melee reach and cooldown are the held prefab's `maxDistance` and
  `repeatDelay` (+50 ms margin, so a swing never lands inside the server's attack cooldown).
- Aim (`aim`): eye ray against rsf-physics (`Layers.Client.Melee`); a network entity's own
  collider gives its id, else the entity whose origin is within 0.6 m of the ray. Hit material:
  wood on the Tree layer, rock otherwise.
- E (`interact`): by the prefab root's scripts in the install (`behaviour::root_scripts`):
  CollectibleEntity/WorldItem/DroppedItem → Pickup; LootContainer/BoxStorage/StorageContainer/
  DroppedItemContainer → RPC_OpenLoot.
- Panel (`panel`): main/belt/wear plus the loot container (opens with a loot session; closing
  sends `inventory.endloot`). Drag a slot onto a slot = MoveItem (whole stack); onto the backdrop
  = ItemCmd drop. Uses Bevy UI picking (`bevy_picking`, `ui_picking`).
- Autopilot: `aim`, `aimat <netid> <lift>`, `approach <netid> <m>` (moderator teleport), `hold`,
  `swing <n>`, `use`, `drop`, `inventory`. `tests/autopilot/actions.txt`: rock at fir 2230 and
  ore 1635 on the m2 save (server `+rsf.save out/m2/proceduralmap.1000.12345.289.sav
  +moderatorid 76561197960265728`).
- Not done: death/respawn screen, chat, vitals, ranged weapons, splitting stacks, a swing
  animation's strike delay (the attack goes out with the click).

## Fidelity frames (`fidelity_mode/`)

`--fidelity <scenes.toml>` renders a tools/fidelity scene file into `--shot-dir`: offline with
`--map` (camera placed per scene), or joined (`--connect`) to a server running `+rsf.director`,
capturing on its signal file. Window size, FOV, MSAA and tonemapping come from the scene file and
its preset; the HUD is off. `--perturb fov=2,cam=0.5,exposure=1.2,grey=<material>` exists for
the harness self-test. `--scenes a,b` renders only those scenes of the file. `--watch` (offline):
after the last scene the app stays up; shader modules are re-read from `assets/shaders` when
their files change (`shader_reload`, live in the window), `<shot-dir>/rerun` renders and dumps
the scene list again (1.5 s settle instead of the scene's), `<shot-dir>/quit` exits, and each run
writes its number to `<shot-dir>/watch.txt`; `tools/fidelity/loop.sh --watch` drives it. Live joins now also apply `ForceViewAnglesTo` and track EnvSync's clock
(the sun follows it in fidelity mode). Full workflow: `docs/client/FIDELITY.md`.

## Not done

- Unity's static flag is editor-only (absent in player builds); nothing is batched as static.
- `RendererLOD.minDistanceMultiplier`, `MeshShadowLOD`, occludee parameters, impostor
  billboards' runtime rotation, LOD cross-fades: not read.
- `ConditionalModel` (building-block variants), `RandomStaticPrefab` (needs the world seed):
  not spawned.
- Particles, lights, decals: not drawn. SkinnedMeshRenderers draw GPU-skinned; Animators run
  their controller (state machine, blend trees, cross-fades), animals driven by their network
  motion and montage RPCs (`--no-anim`: bind pose; `--anim-script`: offline driver demo);
  docs/client/ANIMATION.md.
