# rsf-game scope inventory: what is left for a full client

Date 2026-12-12. Goal (docs/design/CLIENT.md): "looks and plays like the Unity client and runs
faster". Client build 26140533 (IL2CPP, Unity 6000.3), server decompile 26139947.
**M-play** = a playable session on our server (join, move, gather, craft, build, fight,
die/respawn). **M-parity** = visual/audio/feel parity with vanilla.

## 0. Evidence and its limits

| Source | Command / file | Caveat |
|---|---|---|
| Install object census | `rsf-assets-scan --no-parse`, `--dump-trees <ids>` (25 bundles, 54.1 GB, 5.9 M objects) | counts include scene copies of prefabs |
| Component census | `rsf-assets-scan --scripts A,B,..` counted by `== <Script>` header | instances, not distinct prefabs |
| Shader census | `rsf-assets-scan --shaders` (9,336 materials, 218 shaders used, 550 Shader objects) | workshop skin materials are downloads, not in the install |
| Prefab census | `rsf-game --list .prefab` (16,547 catalog paths), bucketed by path regex | buckets overlap |
| Client type census | `out/il2cpp/26140533/inspector/methodDefinitions.tsv` joined to `out/decomp/26139947/src` file names | method rows are inflated by the obfuscator (BasePlayer: 3.7k distinct rows vs 973 server methods): relative signal only; 1,804 of 5,996 Assembly-CSharp types have hashed names |
| Client-bound RPCs | grep of `ClientRPC(..., "Name"` literals in `out/decomp/26139947` | lower bound; `task rsre -- xref 26139947 rpcs` could not run (`C:\rust-builds\staging-26139947` absent) |
| Client→server surface | `data/surface/26139947/surface.json` | 638 RPCs, 2,394 console commands |

- `research/13-client-visual-data.md` does not exist; `research/il2cpp/*` now lives in `docs/archive/il2cpp/`.
- `out/fidelity/` is absent: every vanilla capture behind the FIDELITY-RESULTS.md tables is gone
  (research/client/post-stack.md § 4). Numbers below quoted from that doc are not re-runnable today.
- No vanilla frame-time numbers exist (docs/client/BENCH.md): "runs faster" is unmeasured.

## 1. What exists today

LOC: rsf-game 27.6k Rust + 3.6k WESL (33 shader files), rsf-assets 17.9k, rsf-client 9.1k.

| Subsystem | Where | State | Verified against vanilla by |
|---|---|---|---|
| Bundle reader, typed decoders, catalog, resolver | `rsf-assets` | all 25 bundles mmap'd; typed Mesh/Texture/Material/Transform/SMR/Animator/Clip/Avatar/Controller; **no RectTransform decode** (`--prefab gameui.prefab` fails: "Transform decoder given class 224"), no AudioClip, no ParticleSystem, no Light | `--verify-typed` (typed vs generic, bitwise); mesh AABB sample |
| Textures | `rsf-assets::upload`, `rsf-game/stream.rs` | BC pass-through, crunch→BC, distance streaming with VRAM budget | `--verify-crunch`, `--array-check` |
| Materials: Standard, Blend 4-Way/Layer, Terrain Blend, Foliage | `material/` | 11 shaders = 6,659 of 9,336 materials (71 %); rest via fallback | `shader-oracle sweep` vs client DXBC: Standard 27/30, Layer 14/16, 4-Way 9/10 exact |
| Prefabs + Rust LOD components | `prefab/`, `spawn.rs`, `lod/` | MeshLOD, RendererLOD, TreeLOD, LODGroup, HLOD, nested tree/bush | LOD distances traced (docs/archive/il2cpp/lod-distance.md); no frame diff |
| Terrain | `terrain/` | quadtree mesh, 8-splat Terrain.v3 shader, biome tint | `shader-oracle reference` vs Terrain.v3 DXBC |
| Deferred lighting (RRP port), sun cascades, PCSS | `rrp/` | default path | G-buffer within 1 %, light accumulation 0.96–1.00 on standard surfaces (lost captures) |
| Sky, exposure, grading, Hable | `sky/`, `lighting/` | TOD sun/moon/scatter, biome post volumes, fog floor | runtime tracer globals to 5 digits (lost capture) |
| Volumetric clouds | `sky/clouds/` | behind non-default `clouds` feature | traced globals; not landed |
| Reflection probe | `probe/` | scene-rendered 64² cube (default feature) | docs/archive/il2cpp/reflection-probe.md |
| Ocean | `water/` | baked-wave ocean, medium quality, reflections off | globals match (3 % colour); water pass SSIM 0.26–0.72 |
| Grass/flowers | `grass/` | CPU port of placement kernel, 142 placements | kernel traced; seeds unknowable; denser/taller than vanilla |
| Skinning + Animator (generic) | `rsf-assets::anim`, `rsf-game/anim` | GPU skinning, clip sampler, controller interpreter, 6 animal controllers, montage RPCs | unit tests + install tests only; **no vanilla state/bone diff yet** (ANIMATION.md § Needs a vanilla comparison) |
| Entity stream + interpolation | `net/` | prefab per network entity; vanilla `PositionLerp` rules | docs/archive/il2cpp/interpolation.md; tap replay |
| Join + movement | `join.rs`, `player/` | loopback join (dev or Steam ticket), predicted walk/sprint/duck/jump | 0 AntiHack corrections on rsf-server autopilot; speeds are AntiHack's, **not** a port of `PlayerWalkMovement` |
| Actions | `play/` | belt select, melee swing, pickup, open loot, drag-move, drop, console | autopilot `actions.txt` on rsf-server |
| UI | `hud.rs`, `play/panel.rs` | debug HUD + one bevy_ui inventory/loot panel | none (not vanilla's UI) |
| Protocol client | `rsf-client` | join, tick, 40+ generic RPCs via bots, `ServerRpc` decodes **6** client RPCs (StartLoading, FinishLoading, ForceViewAnglesTo, ForcePosition, PlayMontage, StopMontage) | bots on vanilla 26139947 (HEADLESS-CLIENT.md § Verified); encryption 0 and loopback only |
| Fidelity / bench / state harness | `fidelity_mode/`, `bench_mode/`, `tools/fidelity`, `tools/shader-oracle`, tracer | per-pass diff, draw matching, state dump, benchmark scene `monument` | self-tests; vanilla side needs new captures |

Not present at all: particles, lights other than sun/moon, decals, audio (Bevy audio feature is
off), players (capsules), viewmodel, clothing, ragdolls, vitals, chat, crafting, building,
ranged weapons, death screen, map, settings/keybinds, CUI, voice, vehicles' client side.

## 2. Vanilla client subsystems

Size columns: install counts unless marked `il2cpp` (method rows, relative). Need: P = M-play,
V = M-parity only, P* = a reduced form is needed for M-play.

### 2.1 World rendering

| Item | Size signal | Have | Depends on | Need |
|---|---|---|---|---|
| Standard-family surfaces | 6,253 materials / 9 shaders | yes (oracle-checked) | — | P done |
| Rust/Standard variants (Cloth, Decal, Wind, Glare, Wire, Livestock, Snow Area, Particle) | 582 materials / 12 shaders | drawn as plain Standard | material types (cloth/SSS/aniso) | V |
| Unity Standard, Autodesk, Developer/*, Unlit/* | 569 / 23 | fallback | — | V (cheap: map to Standard) |
| Custom surfaces (glass, refraction, pumpkin, neon, ice, critter vertex anim) | 125 / 29 | fallback | refraction pass | V |
| Cliff / TerrainHole / Deferred Normals | 34 / 10 | fallback | terrain meld | V |
| Skin, Hair, Fur, Liquid | 86 / 5 | fallback (fur shells pale) | skinning | V (P* for a non-grey player) |
| Deferred decals | 171 materials, **8,484** `DeferredDecal` | none | G-buffer write pass | V |
| Lights | **62,790** Light, 1,443 `LightEx`, 3,995 `LightLOD`, 2,087 `VehicleLight`, `VolumetricLightBeam` | sun/moon only | deferred point/spot + shadows, LightLOD | P* (night and interiors are unplayable without torch/fire/lamp light), V |
| Environment volumes / indoor ambience | 5,141 `EnvironmentVolume` | none (outdoor factor 1 assumed) | lights, probe | V |
| Rivers, lakes, moonpool, underwater, refraction, caustics, SSR/planar | 9 shaders / 23 materials, 80 `WaterBody`, 18 `WaterVolume` | ocean only; ribbons with placeholder material | refraction copy pass | V (P*: swim needs water level, `OceanSim::raw_height` exists, unused) |
| Sky: stars, moon mesh, cloud billboards, froxel fog, storm/rain/snow | 16 shaders, `VolumeClouds` (il2cpp 573), `SpatialBiomeFog` (410), Climate (459) | sun/scatter/fog floor; clouds behind a feature | weather replication (have) | V |
| Weather particles (rain, snow) | `Particles/Rain`, weather prefabs | none | particle system | V |
| Foliage extras | 515 `FoliageDisplacement`, wind zones, `DecorSpawn` rocks/sticks | not ported | displacement RT | V |
| Impostors / indirect instancing / occlusion | `Rust.Rendering.IndirectInstancing` (il2cpp 300+ each), `OcclusionCulling` (488), ImpostorAsset 208 | none; nothing batched (FIDELITY-RESULTS: frame is CPU-bound in Bevy's render world) | own draw path | **perf goal** |
| `ConditionalModel`, `RandomStaticPrefab` | 1,237 `ConditionalModel` | not spawned | building | P (building pieces) |

### 2.2 Post (research/client/post-stack.md)

| Item | Size | Have | Need |
|---|---|---|---|
| Exposure, grading, Hable | — | yes | done |
| Vignette, bloom + dirt, sharpen, FXAA | ~700 LOC est. | none | V |
| SSAO (Amplify, 3 shaders / 45 passes) | ~1k | none | V |
| Motion vectors → TAA / SMAA / motion blur, DoF, contact shadows, DLSS | 1.5k+ | none | V (tier 3) |
| Gameplay screen effects: hurt/blur/frost/greyscale/wet overlays, NVG, scope/binocular, flashbang | 213 `ScreenRotate`, 210 `ScreenBounce`, 209 `ScreenFov`, 33 `NVGCamera`, `Effects/Scope Effect` | none | P* (hurt + low-health feedback), V |

### 2.3 Characters and animation

| Item | Size | Have | Depends on | Need |
|---|---|---|---|---|
| Humanoid muscle retargeting | 2,451 clips (43.5 %), 18 humanoid avatars (skinning-probe.md) | none | clip sampler (have) | P* (any animated player) |
| Player Animator | `PlayerAnimation`: 5 layers, 111 states, 21×1D + 2×2D simple + 13×2D freeform trees; avatar masks 19 | interpreter lacks 2D trees, masks, additive, sub-machines, override controllers | retargeting | P* |
| Player model assembly | 568 `PlayerModelSkin`, 32 `SkinSet`, 13 `HairSet`, `SkinnedMultiMesh`; `PlayerModel` il2cpp 1,894 (server 16) | capsule | skinning, IL2CPP trace of appearance seeding | P* (a default body), V (exact faces) |
| ModelState → params, signals, gestures | 18 flags, 12+ signals, 45 `GestureConfig` | not decoded in rsf-client; **rsf-server does not broadcast `OnModelState` on change** (REAL-CLIENT-JOIN.md § Not sent yet) | server work | P* |
| Clothing | 402 `Wearable`, 338 `ItemModWearable`, 525 prefabs, 44 `ViewmodelClothing` | none | player rig; bone rebind by name; occupation masks | V (P*: armour is gameplay-visible) |
| Workshop skins | `Rust.Workshop` (il2cpp 6.2k), 167 `Skinnable`, 415 `ConstructionSkin` | none | Steam download + material override | V |
| Viewmodel | 310 `ViewModel`, 224 `BaseViewModel`, 226 `ViewmodelBob`, 218 `ViewmodelSway`, 150 `IronSights`; 118 controllers in skinnables.preload | none | generic animator (have), viewmodel camera/FOV | P* (hands + tool; could ship M-play with worldmodel-in-hand) |
| Animals (Gen2) | 6 controllers ported; `LegsAnimator` (2,289), FSpine/FLook/Tail, ground conform | locomotion + montages | — | V |
| NPC players (scientists etc.) | 180 npc prefabs | none | player rig | P* (PvE), V |
| Ragdolls / corpses | 26 `Ragdoll`, 110 corpse prefabs, `Ragdoll` il2cpp 246 | none | physics (rapier/PhysX joints) | V (P*: a static corpse to loot) |
| Cloth / soft bones | `Facepunch.BurstCloth`, `EZSoftBone`, 6 `ClothLOD` | none | — | V |
| Blend shapes | rare (3 in 1/10 sample) | none | — | V |

### 2.4 Effects and particles

| Item | Size | Have | Need |
|---|---|---|---|
| Effect dispatch (`Effect` message, `EffectLibrary`, pooling) | 202 `Effect.server.Run` call sites in server code; 2,255 `EffectRecycle` | Effect message not handled | P* (foundation for hit feedback and sounds) |
| Effect prefabs | **2,548** fx prefabs (375 impacts, 106 decals, per-weapon muzzle/shell/eject sets) | none | V; P*: ~20 (hit, gather, footstep-less) |
| Shuriken particle simulation | **11,647** ParticleSystem (426 in content, rest in scenes), 483 `ParticleSystemLOD`, 625 `ParticleSystemContainer` | none; no typed reader | V |
| Particle/FX shaders | 54 shaders / 842 materials (soft particles, refraction, 6-point lit smoke, flares, beams) | none | V |
| VFX Graph | **0** VisualEffect objects (VFXModule is linked but unused) | — | not needed |
| Gibs, debris | 21 `Gib`, 34 gib prefabs | none | V |
| Flares, laser beams, tracers | 35 `Rust/Flare` materials, 18 `LaserBeam`, 68 projectile prefabs | none | V (tracers P*) |

### 2.5 Audio

| Item | Size | Have | Need |
|---|---|---|---|
| Clip decode | 11,405 AudioClip in `audio.bundle` (FSB5; PCM + Vorbis, 12-client-assets.md § 4) | none | P* |
| `SoundDefinition` playback (variation, falloff curves, distance layers, occlusion, `OnePoleLowpassFilter`) | 4,716 `SoundDefinition`, 4,257 `SoundPlayer`, 58 `SoundClass`, 483 AudioSource; `Sound` il2cpp 578 (server 5) | none | P* (footsteps and gunshots carry gameplay information) |
| Ambience, reverb, music | 12,033 `AmbienceEmitter`, 218 `AmbienceDefinition`, 32 `ReverbSettings`, 506 `MusicClip`, 21 `MusicTheme`, 102 `MusicZone` | none | V |
| Voice chat | `PlayerVoiceRecorder`/`Speaker`, `VoiceProcessor`; no Opus assembly in the client's managed list (codec path untraced) | none | V |
| Instruments, boombox, cassettes (MIDI) | `InstrumentKeyController` (459), `Melanchall.DryWetMidi` | none | V |

### 2.6 UI

Stack: uGUI (1,298 Canvas, **130,383** RectTransform, 116,622 CanvasRenderer, 9,779 Sprite, 56 TMP
materials) + `Rust.UI` (RustText/RustButton/…) + `Facepunch.Flexbox` + TextMeshPro; `Rust.UI.Toolkit`
(UI Toolkit) is present and small. Game UI is one prefab (`ui/gameui.prefab`) plus `ui/menu2` (54
prefabs). 304 `UI*` types, ~368 UI-named types (il2cpp ~19.8k rows); 47 UI shaders / 181 materials.

| Item | Size (il2cpp rows unless noted) | Have | Need |
|---|---|---|---|
| UI foundation: layout (RectTransform anchors, layout groups, Flexbox), sprites/9-slice, TMP SDF text, masks, input focus, localisation | install counts above | bevy_ui only; rsf-assets cannot read RectTransform | P* (own widgets) / V (interpret vanilla prefabs) |
| HUD: vitals, belt, crosshair, compass, notices, interaction prompt, item-gain notes, team, tooltips | `Crosshair` 459, 4,884 `Tooltip`, `VitalNote` 55, `UIBelt` 24 | debug HUD | P |
| Inventory, wear, loot panels (32 `LootPanel` kinds), split, drag, item icons (1,338 `ItemIcon`) | `ItemIcon` 336, `LootPanel` 87 + oven/shop/slot/beehive… | one generic panel, whole-stack move | P |
| Crafting, quick craft, queue, blueprints, tech tree | `TechTreeDialog` 252, `QuickCraft` 121, `UIBlueprints` 101 | none (bots use `craft.add`) | P |
| Death screen, respawn/sleeping-bag map | `UIDeathScreen` 102, `SleepingBagButton` 83 | none | P |
| Chat, console, F1 item list | `UIChat` 216 | bare console | P |
| Map + markers | `MapView` 499, `MapInterface` 185, `Custom/Map` shader | none | P* (map image is server data), V |
| Radial (pie) menu: build, upgrade, gestures | `PieMenu` 123 | none | P |
| Device panels: code lock, workbench, repair, research, mixing, vending, computer station, phone, signs/painting, vehicle editing | `PhoneController` 530, `VendingMachine` 449, `Signage` 413, … | none | P* (code lock, TC, workbench, furnace), V (rest) |
| Plugin UI (`CommunityEntity` AddUI/DestroyUI JSON → uGUI) | `CommunityEntity` 291 (server 18) | none; server side: proto + plugin hook tests | P* for modded servers; V for vanilla |
| Main menu, server browser, settings, keybinds, store, Steam inventory, skin viewer, workshop editor | `UI_Store` 591, `UI_MainMenuManager` 333, `UI_ServerBrowserPage` 329, `SkinViewer2` 398, 653 MB `ui/store.bundle` | CLI flags | P* (settings + keybinds), V (browser), out of scope candidates (store, workshop) |

### 2.7 Input, movement, prediction

| Item | Size | Have | Need |
|---|---|---|---|
| `PlayerWalkMovement` port (accel, friction, slopes, jump, ladders, swim, crawl, wounded, mounted) | il2cpp 275 (server 1 = shell) | hand model tuned to AntiHack, walk/sprint/duck/jump only | P (swim, ladder, fall damage feel), V (exact) |
| `PlayerEyes`, view bob, lean, third person, camera modes | `PlayerEyes` 449 (server 32) | first person + debug fly | P* |
| `PlayerInput`, bindings, `InputState` buttons | `PlayerInput` 264; `Facepunch.Input`, Unity.InputSystem | hard-coded keys | P |
| Client convars | 317 `[ClientVar]` + 250 `[ReplicatedVar]` visible in server code; client-only ones uncounted | CLI flags; LOD quality read from client.cfg | P* (replicated vars), V |
| Entity interpolation / parenting / mounted poses | — | lerp rules ported | parenting + mount P* |

### 2.8 Held items and gameplay

| Item | Size | Have | Need |
|---|---|---|---|
| Held entity framework (deploy/holster, `HeldEntity` il2cpp 562) | 292 `.entity` prefabs, 1,307 item definitions | belt select + melee | P |
| Melee / gather | 56 `BaseMelee` | swing at click, no strike delay | P (finish) |
| Ranged: `BaseProjectile` (recoil, aimcone, reload, mods), bows, launchers, throwables, flamethrower | 62 `BaseProjectile` (il2cpp 563), 3 bows, 4 launchers, 6 thrown | rsf-client bots send `CLProject` + `OnProjectileAttack` | P |
| Client-authoritative `Projectile` flight (gravity, drag, ricochet, penetration, water) | 74 `Projectile` (il2cpp 301, server 10) | none in rsf-game | P; server validates every hit (docs/server/COMBAT-GUNS.md) |
| Hit detection client side (`HitTest`, hitboxes, `GameTrace`) | 374 `HitboxDefinition` | ray vs baked colliders; no player hitboxes | P |
| Building planner: ghost, socket search, placement rules, hammer | 2 `Planner` (il2cpp 352), 1,133 `Construction`, 1,055 `Deployable`, 92 guide prefabs | none (bots send `DoPlace`) | P; socket rules exist server-side (`crates/rsf-server/src/building/`) and should be shared |
| Medical, food, tools (torch, flashlight, chainsaw, fishing, detonator, binoculars, camera…) | per-class | none | P* (bandage/syringe/eat), V |
| Wire/hose tool | `WireTool` 526 | none | V |

### 2.9 Vehicles, building, world interaction, net, anti-cheat-facing

| Item | Size | Have | Need |
|---|---|---|---|
| Vehicles and mounts (server-simulated; client sends input, renders, interpolates, camera, audio) | 757 prefabs, 28 `BaseVehicle`; il2cpp `RidableHorse` 850, `ModularCar` 546, `BaseSubmarine` 528, `Bike` 516, `TrainEngine` 446 | none | V (P* = mount/dismount + input for horse and one car) |
| Building rendering: grades/skins, `ConditionalModel`, stability tint, damage states, demolish/rotate UI | 1,157 building-core prefabs, 415 `ConstructionSkin`, 72 `BuildingBlock` | prefab drawn at spawn; no grade/skin/conditional | P |
| Doors, locks, boxes, TC, furnaces, bags, signs | 260 `Door`, 1,339 deployable prefabs | open loot only | P |
| Electricity / industrial / fluid UI | 226 `playerioents` prefabs, `IOEntity` il2cpp 390 | none | V |
| Client RPC handlers | **≥323** distinct client-bound RPC names in 176 server types | 6 decoded | P (≈40: effects, signals, model state, loot, craft, notices, death), V (rest) |
| Demos, spectate, killcam | `Rust.Demo`, 20+ `Demo*` types (`DemoShotRecorder` 251) | tap replay stands in | V / optional |
| EAC, `server.encryption` 1/2, non-loopback | — | rejected by design (rsf-client is loopback-only) | policy decision, not engineering |
| Server-validated behaviour | AntiHack movement (ported oracle: rsf-antihack), eye/melee/projectile validation, tick cadence 32 Hz, keep-alive | movement only: 0 corrections | P for each new action |

## 3. Milestones

Sizes: S < 1k LOC, M 1–3k, L 3–8k, XL > 8k (new Rust + WESL; rough).

### Foundations (serial; each unlocks a parallel set)

| # | Foundation | Size | Unlocks |
|---|---|---|---|
| F0 | **Decisions**: UI route (own bevy_ui widgets vs an interpreter of vanilla's uGUI prefabs); non-loopback policy; what "faster" is measured against (vanilla benchmark scenes need a launch path, research/14 § Launch path) | — | everything UI; perf work |
| F1 | rsf-client protocol layer: client-RPC dispatch table by name hash, entity state for players (ModelState, held entity, inventory, metabolism), `Effect` message, signals, notices; typed `Action`s for craft/build/weapons (bots already send most) | M | every gameplay item |
| F2 | UI kit: panels, grid slots, item icons (Sprite read), text, drag/split, modal/focus, keybind map, settings store (`client.cfg`) | M (own) / XL (uGUI interpreter incl. RectTransform, layout groups, TMP, Flexbox) | all panels |
| F3 | Effect runtime: `Effect` → prefab spawn/pool/attach, lifetime; particle reader + CPU/GPU sim + 3–4 particle shader families | L | all fx, impacts, muzzle, weather |
| F4 | Audio runtime: FSB5 (PCM, Vorbis setup rebuild), mixer, `SoundDefinition` semantics, 3D falloff | M | all sound |
| F5 | Humanoid: muscle → bone retarget; interpreter gaps (2D trees, masks, additive layers, override controllers, sub-machines) | M–L | players, NPCs, clothing, third-person held anims |
| F6 | Light pass: deferred point/spot lights with LightLOD/LightEx, shadows for a few | M | night play, fire, torches, muzzle flash |
| F7 | Server: broadcast `OnModelState`, default items, metabolism updates, `Effect`s the client needs (REAL-CLIENT-JOIN.md § Not sent yet) | S–M | live checks of F1/F5 against our server |

### M-play (in dependency order)

| # | Milestone | Needs | Size |
|---|---|---|---|
| P1 | Survive loop: vitals HUD, belt, full inventory (split, wear), pickup notes, chat, death screen + respawn, hurt feedback | F1, F2 | M |
| P2 | Gather + craft: strike-delay melee, gather effects/sounds, crafting + queue UI, workbench/furnace/box panels | F1, F2 (F3/F4 minimal) | M |
| P3 | Movement completeness: `PlayerWalkMovement` trace + port (swim, ladders, fall, crawl), camera/eyes, mount/dismount | IL2CPP decompile; rsf-antihack replay | M |
| P4 | Build: planner ghost + shared socket rules, radial menu, hammer, grades/`ConditionalModel`/skins, doors, locks, TC | F1, F2; server `building/` | L |
| P5 | Fight: ranged weapons (recoil, aimcone, reload, attachments), `Projectile` flight, hitboxes on players, tracers, damage indication | F1, F3, F5 (visible opponents), F6 | L |
| P6 | Players visible: default body + held worldmodel + ModelState animation; corpses lootable | F5, F7 | L |
| P7 | Viewmodel: arms + held item, deploy/attack/reload, bob/sway/punch, iron sights | generic animator (have), P5 | M |

M-play exit: a scripted autopilot session on rsf-server doing join → gather → craft → build →
shoot a second client → die → respawn with 0 AntiHack/projectile rejections, plus `task capdiff`
against a real-client session for the same actions.

### M-parity

| # | Milestone | Needs | Size |
|---|---|---|---|
| V0 | Re-take vanilla captures (tier 1 + tier 2) and a vanilla perf baseline | harness (have) | S |
| V1 | Remaining surface shaders: decals (deferred), skin/hair/fur/cloth, cliffs, glass/refraction, Rust/Standard variants, emissive/wind | oracle | L |
| V2 | Post tier 2/3 (post-stack.md § 5) | V0 | M–L |
| V3 | Water rest: rivers, lakes, underwater, refraction, reflections; clouds landed, froxel fog, stars/moon, weather | F3 for rain | L |
| V4 | Full effect library parity (2,548 prefabs, 11.6k systems) incl. decal projection, gibs, flares | F3 | XL |
| V5 | Full audio: ambience, reverb, occlusion, music, voice, instruments | F4 | L |
| V6 | Clothing, skins (workshop download), exact appearance seeding, hair, cloth sim, ragdolls, IK (LegsAnimator, look-at), animal procedural layers | F5, P6 | XL |
| V7 | UI parity: every panel and menu in vanilla's layout; CUI; map; server browser; settings | F2 | XL |
| V8 | Vehicles client side (horse, cars, boats, helis, trains, subs, siege): input, camera, visuals, audio | P3, F3, F4 | L |
| V9 | Devices: electricity/industrial/fluid UIs, wire tool, signs/painting, phones, CCTV, vending, instruments | F2 | L |
| V10 | Performance: GPU-driven instancing/batching, occlusion culling, impostors, light culling; beat vanilla on its benchmark scenes | V0 baseline | L |
| V11 | Demos, spectate, killcam | — | M |

### Parallelisable sets (disjoint modules once the named foundation lands)

| After | Independent agents (module) |
|---|---|
| now (no foundation) | F1 (`rsf-client`), F3 reader+sim (`rsf-assets/typed/particle*`, `rsf-game/fx/`), F4 (`rsf-assets/audio`, `rsf-game/audio/`), F5 (`rsf-assets/anim/human*`), F6 (`rsf-game/rrp/lights*`), P3 (`player/`), V0, V1 per shader family (`material/<family>.rs` + one WESL each; assign shader UUID ranges and target dirs, see memory parallel-agents-rsf-game), V2 (`lighting/post*`), V3 water vs sky |
| F1 + F2 | one agent per panel: vitals/belt, inventory, crafting, death/respawn, chat, loot kinds, radial, code lock/TC (`rsf-game/ui/<panel>.rs`) |
| F1 + F3 + F4 | weapons (P5), gather feedback (P2), building feedback, per-category fx/sound wiring |
| F5 | players (P6), NPC scientists, clothing (V6), third-person held animation; viewmodel (P7) needs only the generic animator |
| P6 | ragdolls, hair, cloth, IK, appearance seeding |

Serial chokepoints: `rsf-client` action/RPC surface (F1), the UI kit (F2), `rust_surface*.wesl`
(shared by every surface family: variants must go through one owner), `Cargo.toml` feature set
(audio), the Bevy render-world draw path (V10 touches everything drawn).

## 4. Risks and unknowns

| # | Risk | Evidence | Mitigation |
|---|---|---|---|
| 1 | **UI volume.** 130k RectTransforms, 1,298 canvases, ~370 UI types; an interpreter needs uGUI layout + TMP + Flexbox semantics that are native Unity code (not decompilable). A hand-built UI will never be pixel-parity | § 2.6 | decide F0 early; hand-build for M-play, re-decide for V7 |
| 2 | **Client logic is IL2CPP + obfuscated.** Every client-only formula (movement, recoil, projectile, viewmodel, appearance seeding, sound) is a Ghidra read; method names are hashes, strings encrypted | tools/il2cpp/README.md; 1,804 hashed types | budget trace time per port; prefer runtime tracer/state dumps |
| 3 | **Server-validated client simulation.** Projectile flight and movement must match what the server replays; our movement is tuned to AntiHack budgets, not ported | README § How it moves; COMBAT-GUNS.md | port from IL2CPP, gate with rsf-antihack replay and `task replay` |
| 4 | **Humanoid muscle space + Unity's native Animator.** Retargeting maths and transition/IK details are engine-internal; our interpreter is "as documented", unverified against vanilla even for animals | ANIMATION.md § Needs a vanilla comparison; skinning-probe.md | build the bone-TRS state dump first |
| 5 | **Shader tail.** 207 of 218 used shaders (2,677 materials) go through the fallback or a lossy Standard mapping; 54 are particle shaders, 47 UI. 332 more Shader objects (post, hidden, compute) are referenced from code, not materials | § 2.1 census | families, not shaders: ~12 more WESL families cover > 95 % of materials |
| 6 | **Particle parity.** 11.6k Shuriken systems; Unity's module semantics (curves, noise, sub-emitters, collision, trails) are native | § 2.4 | subset by module-usage census first (not yet run) |
| 7 | **"Runs faster" is unproven.** No vanilla numbers; our frame is CPU-bound in Bevy's per-view instance preprocessing; nothing is instanced/occluded; lights, particles, UI, players are not drawn yet | FIDELITY-RESULTS.md § RRP shadows; BENCH.md | V0 baseline before more features; own draw path as CLIENT.md already plans |
| 8 | **Lost oracle data.** All vanilla captures are gone; fidelity tables cannot be re-checked | post-stack.md § 4 | V0 |
| 9 | **Server gaps block client checks.** `OnModelState`, default items, metabolism updates, many effects are not sent by rsf-server | REAL-CLIENT-JOIN.md | F7; until then verify against local vanilla |
| 10 | **Scope policy.** Loopback-only, encryption 0, no EAC: "full client" cannot join public servers by design | HEADLESS-CLIENT.md § Policy | owner decision |
| 11 | Workshop skins, store, Steam inventory, voice, Discord/RGB: external services | assemblies list (`Rust.Workshop`, `Discord.Sdk`, `Rust.RGB`) | propose out of scope except skin download |
| 12 | Physics-driven visuals (ragdoll, cloth, vehicle suspension visuals) need a client physics engine; rsf-physics is query-only | § 2.3 | defer to V6/V8 |

## 5. Biggest items by size

1. UI (foundation + ~370 types of panels/menus + CUI).
2. Characters: humanoid rig, player assembly, clothing/skins, viewmodels, ragdolls (BasePlayer and PlayerModel are the two largest client types).
3. Effects/particles (2,548 prefabs, 11.6k systems, 54 shaders, 8.5k decals).
4. Held-item gameplay with server-validated simulation (292 held entities, projectiles, planner).
5. Audio (11.4k clips, 4.7k definitions, 12k ambience emitters).
6. Rendering remainder (lights 62.8k, post tiers, water bodies, clouds/fog, shader tail) and the performance path.
