# 12 — Client assets: what `rustmap-assets` gives a Bevy client, and what's missing

Scope: runtime loading of art from the player's own Rust install into a Bevy client. Audited
`C:\Users\Hexay\rust-map-explorer\viewer\crates\{rustmap-assets,rustmap-format,rustmap-spawn}`
(read-only) and probed the installed client bundles with throwaway Python readers (typetree-driven,
same algorithm as the crate). Module inventory was in `02-local-worldgen-and-tooling.md`
§7 ("`rustmap-assets`", removed 2026-11-21, git history); this report doesn't repeat it. Date: 2026-10-18.

## 1. The install

| | client | dedicated server |
|---|---|---|
| path | `C:\Program Files (x86)\Steam\steamapps\common\Rust\` | `C:\steamcmd\steamapps\common\rust_dedicated\` |
| app / buildid | 252490 / **25903346** (`steamapps\appmanifest_252490.acf:13`) | 258550 / 25902425 (`C:\steamcmd\steamapps\appmanifest_258550.acf:13`) |
| runtime | IL2CPP (`GameAssembly.dll`, no `Managed/`), `D3D12/` dir | Mono |
| Bundles | 23 files, **50.7 GB** | 7 files (no textures/audio/ui) |

Every bundle: `UnityFS` v8, engine `5.x.x` + revision **`6000.3.15x1`**, flags `0x243` (LZ4HC block
info, info at front, `0x200` = pad to 16). **Every data block is stored, codec 0 (uncompressed)**
on both client and server, so a node can be read by plain seek or mmap. SerializedFile v22,
platform 19 (StandaloneWin64), **type trees present in every file**.

| client bundle | size | contents (object counts) |
|---|---|---|
| `shared/content.bundle` | 4.4 GB | 260k GameObject, 57,938 Mesh (1.7 GB), 9,242 Material, 521 Shader, 38 ComputeShader, 5,038 AnimationClip, 1,564 Avatar, 35 AnimatorController, 4,097 SkinnedMeshRenderer, 6,054 LODGroup, 426 ParticleSystem, 23k MonoBehaviour; `.resS` 1.77 GB |
| `shared/assetscenes.bundle` | 0.9 GB | 30 scenes (+`.sharedAssets`): 1.1M GO, 539k MeshRenderer, 11,570 ParticleSystem, 69k Light, 7.4k SkinnedMeshRenderer, 458 AnimationClip |
| `shared/textures.{0..4}.bundle` | 30.6 GB | ~17k Texture2D, 13 Texture2DArray (terrain), cubemaps, Texture3D |
| `textures/textures.{0..9}.bundle` | 10.6 GB | ~39k Texture2D (+Sprite/TextAsset per texture) |
| `shared/monuments.bundle` | 2.9 GB | 856 Texture2D, all **inline** (2.8 GB in the SF, not `.resS`) |
| `shared/audio.bundle` | 1.7 GB | 11,289 AudioClip; payload in `.resource` (FSB5) |
| `shared/skinnables.preload.bundle` | 9 MB | 609 SkinnedMeshRenderer, 129 Animator, 118 AnimatorController (skins) |
| `shared/items.preload.bundle` | 2.5 MB | item definitions (MonoBehaviour) |
| `maps/maps.bundle` | 109 MB | 33 scenes incl. `Procedural Map`, test islands, `Prefabs` |
| `ui/store.bundle` | 653 MB | UI (RectTransform/CanvasRenderer/Sprite) |

## 2. Does the reader handle this build?

Yes for the container and type trees; with one real bug and one scaling problem.

| item | status | ref |
|---|---|---|
| UnityFS v8 header, block/node tables, LZ4/LZ4HC, stored blocks | ok | `unityfs.rs:93-161`, `:200-211` |
| **data_start misses the 16-byte align after block info (flag 0x200)** | bug. This *is* the unexplained `skew` (+5/+14 notes). Measured on this build: 2-13 bytes per bundle (content 4, textures.0-4 13, textures/ 6-9). Worked around by the 64-byte header search and `+ skew` at every payload read. Fix: align `data_start` up to 16 when `flags & 0x200`, then delete `skew`. | `unityfs.rs:159`; `serialized.rs:36-40,103-133`; `mesh.rs:89`; `slice.rs:127` |
| SerializedFile v22 header, type table, object table, externals | ok (rejects <22) | `serialized.rs:112-222` |
| ref-types table after externals (SerializeReference) | not read | `serialized.rs:204-211` |
| typetree nodes v19+ (32 B), common-string table | ok | `typetree.rs:35-93` |
| generic Value reader (align, map, PPtr, byte arrays as bytes) | ok | `object.rs:138-277` |
| `[SerializeReference]` (`ManagedReferencesRegistry`/`ReferencedObjectData`) | **fails**: 32 of 23,389 MonoBehaviours in content.bundle (31 `ConversationData`) | `object.rs:153-219` |
| stored bundles read in place | **no**. `Bundle::stored()` exists but is never called. `cache::prepare` always unpacks to a temp file (a second 50 GB copy for the whole client), and `for_each_block` materialises a whole block (one 6-7 GB block for textures.N) | `unityfs.rs:62`, `:181-197`; `cache.rs:79-82`; `slice.rs:62` |
| AssetBundle container (path → path id) | hand layout, not typetree | `assetbundle.rs:53-85` |

## 3. Client vs server bundles

The reader works on client bundles, and they're the intended input: `corpus.rs:13-15` says "Use
CLIENT bundles". The `textures.N` tools (`slice.rs`, `terraintex.rs`) only make sense against the
client. Server `content.bundle` measured: 77k GO (client 260k), 19,965 Mesh (57,938), 22.7k
MeshRenderer (57k), **no Material, no Shader** in the top 30 classes (fewer than 20 of each, if any),
750 Avatar (1,564). The server ships no `textures*`, `audio`, `ui` bundles. Same CAB ids, so a
server-built index joins to client files by CAB + path id. A client must read the **player's client
install**. Server bundles are useless for rendering.

## 4. Object coverage (Q1)

| type | today | evidence / gap |
|---|---|---|
| **Mesh** | partial. Positions, normals, UV0, 16/32-bit indices, submeshes, inline or `.resS` vertices, all 12 vertex formats incl. half/snorm | `mesh.rs:95-166`, `vertex.rs:29-110`. Not extracted: tangent (ch2), color (ch3), UV1-7 (ch5-11), BlendWeight (ch12, f32 x2/x4), BlendIndices (ch13, u32 x1/2/4), `m_BindPose`, `m_BoneNameHashes`, `m_RootBoneNameHash`, `m_Shapes` (blend shapes), `m_MeshLodInfo` (Unity 6 mesh LOD). Compressed meshes error out (`mesh.rs:96`), but **0 of 5,794 sampled are compressed**. Sample (1 in 10 of content.bundle): 59% streamed; normals f16x4 in 59%; 409 skinned; 3 with blend shapes; 830 with ≥2 UV sets; all topology 0 |
| **Texture2D** | header ok (typetree); decode in lib for DXT1/DXT5/BC7 only | `texture.rs:33-111`, `image.rs:13-74`. Formats across all client bundles: DXT5Crunched 20,317 · DXT1Crunched 13,032 · DXT5 11,486 · BC7 5,739 · DXT1 5,730 · RGBA32 1,187 · RGB24 170 · Alpha8 143 · BC4 6 · R8 5 · BC6H 2 · misc 4. **57% crunched.** The crunch decoder exists only in the `extract` bin (`bin/extract.rs:92-101`, `texture2ddecoder::decode_unity_crunch`), and only to RGBA. No crunch→BC transcode (so no GPU-native path), no BC4/BC5/BC6H in lib, inline textures unsupported in `extract` (`:71-74`). 1,022 inline (monuments.bundle) |
| Texture2DArray | header ok; `format` is GraphicsFormat, not TextureFormat (`texture.rs:89-91`) | terrain arrays are GraphicsFormat 100. **Every block has a0>a1** (BC3 alpha-endpoint order) on 20k blocks per array → **BC3/DXT5 sRGB**, but `terraintex` defaults to `--codec bc7` (`bin/terraintex.rs:51`). Re-check before reuse |
| Cubemap / Texture3D | none | 25 cubemaps (mostly BC6H), 2 Texture3D (LUTs) |
| **Material** | ok: shader PPtr, TexEnvs (+scale/offset), colors, floats; heuristic albedo/normal/detail slots, alpha mode | `material.rs:58-114`. Ints and keyword list (`m_ValidKeywords`/`m_InvalidKeywords`) not read, and those pick the shader variant |
| **Shader** | name only (class label) | `bin/assets.rs:28`. See §5 |
| GameObject / Transform | ok: walk with composed column-major matrices, layer, cycle guard | `prefab.rs:87-185`, `transform.rs:16-43` |
| MeshFilter + MeshRenderer | ok, materials per submesh; `m_Enabled` deliberately ignored | `prefab.rs:148-181` |
| MeshCollider | ok (trigger-filtered) | `prefab.rs:161-171` |
| **SkinnedMeshRenderer** | none | 4,097 in content, 609 in skinnables. Fields present: `m_Mesh`, `m_Bones[]`, `m_RootBone`, `m_Materials`, `m_BlendShapeWeights`, `m_AABB` |
| LODGroup | none, by design: `corpus.rs:422` says Rust uses name suffixes | 6,054 LODGroups exist in client content (`m_LODs`, `m_Size`, `m_FadeMode`). Rust's own LOD MonoBehaviours dominate: MeshLOD 1,198, RendererLOD 478, LightLOD 63, DistanceFlareLOD 164, ImpostorAsset 208, MeshCull 228, InstancedMeshFilter 58, RendererBatch 143 |
| **Avatar** | none | `m_Avatar` (skeleton, pose, `m_SkeletonNameIDArray`), `m_TOS` (CRC32 → bone path) |
| **AnimationClip** | none | All 5,038 sampled clips are Mecanim (`m_Legacy=false`, `m_Compressed=false`). Data in `m_MuscleClip.m_Clip.data`: streamed (Hermite keys, 99%), dense (13%), constant (99%), bound by `m_ClipBindingConstant`. Needs the streamed-clip decoder plus binding resolution through `m_TOS` |
| AnimatorController / OverrideController / AvatarMask | none | compiled state machines (`m_Controller.m_StateMachineArray`), 35 + 118 |
| **AudioClip** | none | 6,437 PCM + 4,852 Vorbis (`m_CompressionFormat` 0/1); load types 0/1/2; `m_Resource` → `.resource` at offset; **sampled magic = `FSB5`** (226/226). Mostly mono 44.1 kHz |
| Terrain | ok via `.map`, not Unity TerrainData | `rustmap-format/src/layers.rs:8-14` (height, terrain, water, splat×8, biome×4-5, alpha, topology), `lib.rs:42-57`. Splat names via TerrainConfig MonoBehaviour joined to the albedo array (`bin/terraintex.rs:54-91`). TerrainData exists only in test scenes |
| ParticleSystem | none | readable by typetree (all modules), 426 content + 11,570 assetscenes; simulation is entirely ours |
| MonoBehaviour / ScriptableObject | ok, generic by typetree (minus SerializeReference) | script names resolve through local MonoScript (550 in content). Examples already used: TerrainConfig, SpawnPopulation, loot (`spawngroup.rs`, `lootclass.rs`) |
| prefab id ↔ path, GameManifest | ok | `stringpool.rs`, `manifest.rs` |

`rustmap-spawn` is offline spawn-support computation (`rustmap-spawn/src/lib.rs:1-17`). It has no
client value beyond collider triangles.

## 5. Shaders (Q4)

Measured in content.bundle:
- **521 Shader objects, platform list = `[4]` only (D3D11 / DXBC) for every one.** No Vulkan,
  D3D12 or SPIR-V blobs, even though the client has a `D3D12/` dir.
- `compressedBlob` is LZ4 chunks (78 MB) that decompress to **1.09 GB**. `Rust/Standard` alone: 9
  chunks, 61 MB, **4,080 DXBC containers** (variants).
- `m_ParsedForm` keeps the full shader description: `m_PropInfo.m_Props` (name, description,
  attributes, type, flags, defaults, default texture dim), `m_SubShaders[].m_Passes[]` with
  `m_State` (per-RT blend, zTest/zWrite/cull, each with the property name that drives it, e.g.
  `zWrite ← _ZWrite`), tags, `m_KeywordNames` (Rust/Standard: 44, e.g. `_MATERIALTYPE_*`,
  `_ALPHATEST_ON`, `_EMISSIONMODE_*`, `_DECAL_LAYER*`, `_BIOMELAYER_ON`, `_DETAILLAYER_ON`,
  `_FOLIAGE_INSTANCING_ON`, built-in `DIRECTIONAL/POINT/SPOT/SHADOWS_*`), and per-program
  `m_CommonParameters` (constant buffers, CB bindings, texture params, samplers).
- Built-in render pipeline (forward + deferred passes; Rust/Standard has 4 passes), not URP/HDRP.

Materials by shader (content.bundle, 9,242):

| shader | mats | | shader | mats |
|---|---|---|---|---|
| Rust/Standard | 3,974 | | Particles/Additive (HDR) | 217 |
| Rust/Standard (Specular setup) | 1,000 | | Core/Foliage Billboard | 216 |
| Rust/Standard Blend 4-Way | 522 | | Particles/VertexLit Blended Custom | 207 |
| Rust/Standard Terrain Blend (Specular) | 375 | | Core/Foliage | 178 |
| Rust/Standard Blend Layer | 289 | | Decal/Deferred Decal | 171 |
| Standard (Unity) | 251 | | Rust/Standard Decal | 124 |
| Rust/Standard Cloth (Specular) | 242 | | Rust/Standard Cloth / Core/Skin | 122 / 41 |

Not covered by these materials: Nature/Cliff*, Nature/Water/{Ocean,River,Lake}, Nature/Terrain,
Time-of-Day sky/cloud shaders, and many post FX (`Hidden/PostProcessing/*`, Rust TAA, SSR, SSAO).

What a WGSL rewrite can take from the bundles: the property schema with defaults, the keyword set
per material, the render state per pass, and the CB/texture binding layout. All of that is
structured data our reader already parses (typetree). The DXBC bytecode is reference only. There's
no maintained Rust DXBC→SPIR-V/WGSL path. Disassemble with `D3DDisassemble` (Windows d3dcompiler)
when porting a family by hand. Plan: **hand-write about 8 WGSL families** (Standard metal/spec,
Blend 4-Way/Layer, Terrain Blend, Foliage (+billboard, wind), Cloth/Skin, Decal, Particles
unlit/lit, Water), map Unity keywords to WGSL `override`/shader-def variants, and treat everything
else as a fallback to Standard. No shader source ships, so parity is by eye or capture.

## 6. Ranked gap list (Q5)

Sizes are rough Rust LOC for a new `rsf-assets`-style crate in this repo (lift and clean the
crate's reader, ~1.5k LOC reused). Order follows the requested phases.

| # | work | size | notes |
|---|---|---|---|
| 1 | Fork the reader: fix the 0x200 alignment and drop `skew`; mmap stored bundles (no unpack cache, no whole-block reads); index all 23 bundles by CAB for cross-file PPtrs; handle the SerializeReference registry | 0.8k | prerequisite. Base on `unityfs.rs`, `serialized.rs`, `typetree.rs`, `object.rs`, `assetbundle.rs`, `corpus.rs` by_cab idea |
| 2 | Typed views instead of a `Value` tree for hot types (Mesh, Texture2D, Material, Transform, renderers): typetree→offset plan per type, zero-copy | 0.6k | `Value` boxes every field (`object.rs:13-23`); fine for tools, slow for 260k GOs at load |
| 3 | Mesh → Bevy `Mesh`: all channels (tangent, color, UV0-7), submeshes as separate primitives, Unity→Bevy handedness (flip z, reverse winding) | 0.4k | extends `mesh.rs`/`vertex.rs` |
| 4 | Textures → GPU: BC1/3/4/5/6H/7 uploaded as-is (wgpu `TEXTURE_COMPRESSION_BC`), crunch transcoded to BC blocks (not RGBA), mip/streaming selection, sRGB from `m_ColorSpace`, arrays and cubemaps | 0.8k (+crunch→BC ~0.5k) | `texture2ddecoder` only outputs RGBA. A crunch transcoder (port of Unity's crnlib fork unpack-to-DXT) is the one real new codec |
| 5 | Material → Bevy material: shader-name → family table, keywords, ints, render state from the shader's `m_State` | 0.4k | extends `material.rs` |
| 6 | WGSL families for static world: Standard (metal/spec), Blend 4-Way/Layer, Terrain Blend, Foliage+billboard, Decal, Cliff | 2-3k WGSL | §5 |
| 7 | Prefab instantiation: GO/Transform tree → Bevy entities; MeshRenderer; Rust LOD components (MeshLOD/RendererLOD/LODGroup) → distance LOD; ImpostorAsset; StringPool prefabID → prefab | 0.7k | extends `prefab.rs`; prefab ids from `stringpool.rs` |
| 8 | Terrain: `.map` height/splat/biome/alpha/topology → chunked mesh + splat shader using TerrainConfig arrays (BC3) | 0.6k + WGSL | `rustmap-format` covers decode; water/ocean shader separate (~0.5k WGSL) |
| 9 | **Skinned:** SkinnedMeshRenderer, bone weights/indices, bind poses, bones → Bevy `SkinnedMesh`; blend shapes → morph targets (rare) | 0.5k | phase 2 starts |
| 10 | Avatar + AnimationClip: streamed/dense/constant decoders, `m_ClipBindingConstant` → bone path via `m_TOS` CRC32, sampling → Bevy `AnimationClip` | 1.2k | Mecanim only; no legacy curves seen |
| 11 | AnimatorController state machines (layers, transitions, blend trees, parameters), or a hand-written player animgraph driven by netcode | 1.0-1.5k | hand-written is likely cheaper for player/NPC parity |
| 12 | Clothing/skins: skinnables.preload + ItemSkin/WorkshopSkin MonoBehaviours, bone remap onto the player rig | 0.6k | |
| 13 | **Audio:** FSB5 container parse; PCM direct; Vorbis needs the FSB5 setup-header rebuild (codebook table keyed by CRC32, as in fsb5/vgmstream) then `lewton`; SoundDefinition/SoundClass/AmbienceDefinition MonoBehaviours → playback | 0.6k + codebook data | phase 3 |
| 14 | Particles: ParticleSystem module subset (emission, shape, velocity/size/color over lifetime, texture sheet, renderer billboard/stretch) as a GPU or CPU sim + particle WGSL | 2k+ | phase 4; 11.6k systems, mostly in scenes |
| 15 | Lights, LightLOD, reflection probes/cubemaps, sky (Time of Day), post FX | 1.5k+ | as needed |

Critical path for "walk around a textured map": 1 → 2 → 3 → 4 → 5 → 6 (Standard + Terrain only) → 7 → 8.
That's about 5k LOC plus about 1k WGSL before anything skinned.

## 7. Open points
- Confirm the terrain array codec: BC3 by block stats vs `terraintex`'s bc7 default. Decode one
  slice both ways.
- GraphicsFormat 87 (`foam_array_2`) is unidentified.
- Texture streaming: 41 GB of texture payload. Load mips by distance (`image.rs:38-48` already
  picks mips) rather than whole textures.
- The client is IL2CPP: script semantics for MonoBehaviours come from the server decompile
  (`out/decomp/`, never copied) plus typetree field names. Client-only components (MeshLOD,
  SoundDefinition, ...) need the client's `global-metadata.dat` or name-level guessing.
