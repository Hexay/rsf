# rsf-assets

Reader for the Rust client's Unity asset bundles: UnityFS container, SerializedFile v22+ with
type trees, generic `Value` reader, and typed views (mesh, texture, material, transform, prefab
walk, AssetBundle container, `manifest.asset`). Audit and plan: `research/12-client-assets.md`.

Forked from `rustmap-assets` (`rust-map-explorer/viewer/crates/rustmap-assets`), 2026-10-18.

## Reading model

- `Bundle::open` memory-maps the file (memmap2) and parses the directory; nothing is unpacked.
- `Bundle::read(offset, len)` addresses the decompressed block stream. Ranges inside stored
  blocks are slices of the map (every block in this build is stored). LZ4/LZ4HC blocks are
  decompressed on first touch into one owned buffer per block, kept until `release_blocks`.
  A range spanning several compressed blocks is copied into one owned buffer of that length.
- `Section::open` parses one SerializedFile node; object offsets are relative to its bytes, and
  `Value::Bytes` borrows from them, so inline index buffers and texture data are zero-copy.
- `m_StreamData` paths resolve by node name (`Bundle::stream_bytes`), no offset fix-ups.

## Typed reads (`typed`)

Hand-written decoders for the hot classes read an object's bytes straight into plain structs;
bulk bytes (index/vertex buffers, image data, packed vectors) borrow from the section.

- `Section::typed::<T>(o)` / `typed::read::<T>(data, sf, o)` for `GameObject`, `Transform`,
  `MeshFilter`, `MeshRenderer`, `Mesh`, `Texture2D`, `Cubemap`, `Texture2DArray`, `Material`.
  `Section::read` (generic `Value`) stays the slow path for everything else.
- Each decoder lists the type-tree hashes it was written for (`Decode::HASHES`); every
  `TypeInfo` carries `typed::tree_hash` of its nodes (level, type, name, size, meta flag).
  Another tree returns `typed::Error::HashMismatch` naming class and hash — no fallback.
  A decoder must consume the object exactly. Aligns are hard-coded where the tree has 0x4000.
- `Mesh::layout()` → `VertexLayout` → `bind(&mesh.vertex_bytes(bundle)?)` → `attribute(Attribute::…)`
  gives strided views for all 14 attributes in all 12 `VertexFormat`s (`f32::<N>`, `u32::<N>`).
- `Texture2D::data(bundle)` returns the raw block bytes (inline or `.resS`); no decoding.

## Textures for the GPU (`crunch`, `upload`)

- `crunch::unpack` turns Unity's crunch variant (`DXT1Crunched`/`DXT5Crunched`, 57% of the
  install's Texture2Ds) into BC1/BC3 blocks for every level, no RGBA. Vendored and adapted from
  texture2ddecoder 0.1.2 (`src/unitycrunch` + `src/crunch`, MIT OR Apache-2.0, used under MIT;
  itself a port of Unity-Technologies/crunch, zlib) because its API only decodes level 0 to
  RGBA. Changes are listed in `src/crunch/mod.rs`.
- `upload::texture2d` / `upload::texture2d_array` give a `GpuTexture`: a wgpu-shaped
  `GpuFormat`, sRGB flag (`m_ColorSpace` 1, or the array's GraphicsFormat), the full mip chain,
  layer-major (cubemap faces and array slices each carry their whole chain). Block data passes
  through; RGB24/ARGB32/BGRA32 are swizzled to RGBA8; `Role::Normal` decodes to RG8 with Unity's
  `UnpackNormalmapRGorAG` packing (x = r * a, y = g), so DXT5nm and BC5 both work. BC3 decodes
  with `upload/bc3.rs` (colour always 4-colour, as D3D; texture2ddecoder uses BC1's 3-colour
  mode when c0 <= c1). Rows stay in Unity order (bottom first), which Unity UVs sample correctly
  on wgpu.
- Texture2DArray terrain layers are GraphicsFormat 100 = DXT5/BC3 sRGB: decoded as BC7 they are
  noise (`--array-check`). Not mapped: GraphicsFormat 87 (`foam_array_2`, 4 bytes/texel,
  layout unconfirmed), ARGB4444 (1 texture).
- New Unity build: `rsf-assets-scan --dump-trees 1,4,21,23,28,33,43,89,187` prints each distinct
  tree with its hash; update the decoder and its `HASHES`, then re-run the verify below.

## Shaders (`shader`)

- `shader::read(section, object)` gives a `Shader` through the generic reader with the GPU
  programs pruned (`object::read_pruned` steps over named fields without building values):
  ShaderLab name, property schema (kind, attributes, defaults, default texture), keywords, and per
  sub-shader/pass tags and render state (`Driven`: constant or `[_Prop]`-driven blend, ZWrite,
  ZTest, Cull, ...). Tag keys/values are stored upper-case (`LIGHTMODE=FORWARDBASE`).
- `Property::keywords()` expands `[Toggle]`/`[Toggle(KW)]`/`[KeywordEnum(..)]`.
- `shader::usage::active_properties/active_keywords`: what a material sets away from its shader's
  defaults (textures: bound). Values for undeclared properties are inert leftovers.
- Compiled programs need the full read (`object::read`): `shader::program` (D3D11 blob segments,
  per-stage variants of the last non-empty tier), `shader::variant::select_in` (the variant the
  client runs for a keyword set; keywords in every variant are always on), `shader::params::variant`
  (cbuffer layouts with byte offsets, texture/sampler/buffer slots: `m_CommonParameters` merged
  with the variant's parameter blob, whose format is documented in `shader::blob_params`). Unity
  strips RDEF, so this is the only name source. `shader-oracle layouts` checks it over the install
  against the disassembly (2026-10-19: 70632 variants decoded, every variant of the material
  families cross-checked, no mismatch).

## Cross-file references and prefabs

- `Library::open_dir` maps every bundle of an install (`install::client_bundles` finds it).
  `Resolver` indexes each SerializedFile node by name, lowercase, and follows a PPtr `fileID`
  through the file's externals (`archive:/CAB-x/CAB-x`, or a scene section name in
  `assetscenes.bundle`). Sections parse lazily; `Library` costs only the bundle directories.
- `catalog::build` maps prefab paths to root GameObjects. `content.bundle`'s container has no
  `.prefab` entries: assembled prefabs are roots of the `AssetScene` scenes (module docs). The
  catalog keeps `manifest.asset`: `guid_path` (GameObjectRef guid -> prefab) and `pool_path`
  (network prefab id = StringPool hash -> path).

## Rust components (`behaviour`, `lod`)

- `behaviour::behaviour` gives a MonoBehaviour's script name (header read at fixed offsets after
  checking the tree, then its MonoScript); `behaviour::fields` reads its fields generically.
- `behaviour::script_types` names a section's MonoBehaviour types by script without reading an
  object; `layout::script_trees` does it for the whole library and `layout::own_fields` turns one
  tree into the script's fields (names, types, arrays, nesting). `layout::Layouts` loads `rsre
  layouts`' export for what a tree drops (enum members, declaring class); `layout::mismatch`
  compares the two (tools/rsre/README.md § layouts).
- `lod::read` / `lod::read_group` turn RendererLOD, TreeLOD, MeshLOD, MeshCull, GameObjectLOD,
  LODMasterMesh (HLOD) and Unity LODGroup into `Lod`; `lod::NESTED` lists the components that
  instantiate a nested prefab (`nested_guid`). Semantics in the module docs.
- `upload::texture2d_mips` drops top levels (crunch skips decoding them: `crunch::unpack_from`).
- `sky::load`: TOD_Sky/TOD_Time and the global post Volumes of the procedural-map scene, Climate
  (world asset scene) and its WeatherPresets, as plain structs (`sky::gradient` evaluates Unity
  Gradients). `behaviour::in_section` finds a section's MonoBehaviours by script name.
  `rsf-assets-scan --sky` prints them. Semantics: `docs/client/SKY.md`.
- `items::ItemDefs::load(res, catalog)`: every `*.item.prefab`'s `ItemDefinition`, held prefab
  (`ItemModEntity`) and its `BaseMelee` swing; names from `localization::Phrases` (token lookup in
  `assets/localization/en/*.json`, not stale `legacyEnglish`); `rsf-assets-scan --items` diffs with the truth
  `items.json`. `behaviour::root_scripts` names a prefab root's scripts (`--root-scripts <a,b>`).

## Changes from rustmap-assets

- UnityFS: `data_start` is aligned to 16 when flags has `0x200`, and the pre-directory align
  follows `version >= 7`. This was the unexplained per-bundle "skew"; the 64-byte header search
  (`serialized.rs`), `SerializedFile::skew`, and every `+ skew` (mesh, slice, extract,
  terraintex) are gone. `SerializedFile` now rejects a node whose header size doesn't match.
- The extract-to-temp-file cache (`cache.rs`) and the block-walking `slice.rs` are replaced by
  the mmap reader. All readers take `&[u8]` instead of `Read + Seek`.
- SerializeReference type table (`ref_types`) is now parsed; resolving
  `ReferencedObjectData` against it is not (32 MonoBehaviours in content.bundle still fail).
- `image::chain` no longer unwraps; edition 2024; workspace lints.

## Dropped

| module | reason |
|---|---|
| `bake`, `chunks`, `json` | viewer pack/chunk output format (JSON manifests, `.bin` packs) |
| `corpus` | viewer bake orchestration, depends on `rustmap-format`; its CAB/name index is `resolve` + `catalog` |
| `lootclass`, `lootmap`, `spawngroup` | server-side loot/spawn analysis, not client rendering |
| `cache`, `slice` | replaced by the mmap reader |
| `lib::repeated` | CLI flag helper for the dropped bins |
| all `src/bin/*` | viewer/offline tools (bake, texbake, terraintex, extract, lootmap, ...); replaced by `rsf-assets-scan` |

## Tools

`cargo run -p rsf-assets --release --bin rsf-assets-scan -- [<Bundles dir>] [--no-parse]` finds
the client (Steam app 252490) through `libraryfolders.vdf` when no dir is given, parses every
SerializedFile and object, and samples mesh decodes against `m_LocalAABB` (a wrong `.resS`
offset decodes to garbage). Run it in the background; a full pass reads several GB.

`--verify-typed` instead decodes every object of the typed classes both ways, diffs them field by
field (floats bitwise, byte runs by address), cross-checks mesh vertices against `mesh::parse`,
times each path per class, and exits non-zero on any mismatch.

`--shaders` prints a census of every Material by shader: material count, pass state, each
property with how many materials set it, keyword use (about 2 s). `--shaders --material <substr>`
instead dumps matching materials' active values. Save the census under `out/client/`.

`--prefab <path> [--fields <n>]` prints one prefab's GameObject tree with every component
(MonoBehaviours by script, fields up to n chars, GameObjectRef guids as paths).
`--behaviour <script> [--fields <n>]` prints every MonoBehaviour (prefab component or
ScriptableObject, any section) whose script name contains `<script>`, with its section and fields
(e.g. `OceanSettings`, `WeatherPreset`).
`--scripts <A,B>` is the multi-line form for data assets: exact script names, container path,
every field in full, PPtrs as the target's class and `m_Name` (e.g. `FoliagePlacement`).
`--prefab-refs` counts, over every prefab scene, which (script, field) GameObjectRefs name catalog
prefabs: the census behind `lod::NESTED`.

`--verify-crunch` prints a census of every Texture2D/Cubemap/Texture2DArray format (with an
`upload` dry-run of the non-crunched ones), then unpacks every crunched Texture2D with `crunch`
(all levels), decodes level 0 with texture2ddecoder's BC decoder and compares it with
texture2ddecoder's direct crunch decode; non-zero exit on any difference. `--array-check <dir>`
decodes each Texture2DArray's first slices as BC3 and as BC7, scores both and writes PNGs.

`rsf-shader-dump --compute <name> [--out <dir>]` writes a ComputeShader's value tree
(`structure.txt`: kernels, constant-buffer layouts, bindings) and every kernel's DXBC with fxc
disassembly (`docs/client/GRASS.md` uses it for `FoliagePlacement`).
