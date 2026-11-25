# Terrain Blend meld globals: client code (build 26140533)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Static IL2CPP analysis of `GameAssembly.dll` 26140533 with `tools/il2cpp/decomp.py`. Working files:
`out/il2cpp/26140533/trace/terrain-meld/` (untracked).

## Summary

- `TerrainTexturing.%fbfe71b8` (0x187009ed0), called from `TerrainTexturing.Update` when the texturing
  is dirty, copies **five** per-layer floats from `TerrainConfig.Material` (the terrain material) to
  globals of the **same name**: `_Layer{i}_Metallic`, `_Layer{i}_Factor`, `_Layer{i}_Falloff`,
  `_Layer{i}_Smoothness`, `_Layer{i}_SpecularReflectivity`, i = 0..7. Values are uploaded raw: no scaling,
  clamp, gamma or default.
- **Metallic is included.** FIDELITY.md's "without Metallic" was wrong. The name list
  "Factor, Falloff, SmoothnessMult, SpecularReflectivity" came from the `TerrainTexturing.LayerPropID` enum
  (`Metallic` = 16 is a member too; its string is stored once in the metadata, so a search for it misses
  this enum). The shader property for `SmoothnessMult` is `_Layer{i}_Smoothness`.
- The same function also sets `_LayerFallback_Albedo` (copied with `GetColor`, raw, **not**
  linearised), `_LayerFallback_Metallic` and `_LayerFallback_Smoothness` from the same material.
  It also sets `_TerrainParallax`, `Terrain_PotatoDetailTexture/WorldUVScale` and five
  `Terrain_ShoreWetnessLayer_*` globals.
- The Terrain Blend pixel shader reads exactly that set: all 40 `_Layer*` names plus the three
  `_LayerFallback_*` names (`out/oracle/f0/cliff_mid_d/ps.asm`).
- refscene `layer_globals` uses the right names for four of the five, but it skips `_Layer{i}_Metallic` and
  all three fallbacks. rsf-game's `terrain_meld` deliberately drops the terrain metallic, which goes
  against what the client does.

## Formulas

`M = TerrainConfig.Material`. For `i` in 0..8, with `ids[k,i]` built as described below:

| global (= material property read) | value |
|---|---|
| `_Layer{i}_Metallic` | `M.GetFloat(_Layer{i}_Metallic)` |
| `_Layer{i}_Factor` | `M.GetFloat(_Layer{i}_Factor)` |
| `_Layer{i}_Falloff` | `M.GetFloat(_Layer{i}_Falloff)` |
| `_Layer{i}_Smoothness` | `M.GetFloat(_Layer{i}_Smoothness)` |
| `_Layer{i}_SpecularReflectivity` | `M.GetFloat(_Layer{i}_SpecularReflectivity)` |
| `_LayerFallback_Albedo` | `SetGlobalColor(M.GetColor(_LayerFallback_Albedo))`: the serialized colour, raw (SetGlobalColor = SetGlobalVector, so no linearisation) |
| `_LayerFallback_Metallic` | `M.GetFloat(same)` |
| `_LayerFallback_Smoothness` | `M.GetFloat(same)` |
| `_TerrainParallax` | `M.GetFloat(same)` |
| `Terrain_PotatoDetailTexture` | `M.GetTexture(_PotatoDetailTexture)` |
| `Terrain_PotatoDetailWorldUVScale` | `M.GetFloat(_PotatoDetailWorldUVScale)` |
| `Terrain_ShoreWetnessLayer_{Range,BlendFactor,BlendFalloff,WetAlbedoScale,WetSmoothness}` | `M.GetFloat(_ShoreWetnessLayer_<same>)` |

The layer index `i` is the TerrainConfig splat index (the same `i` as `Splat{i}_*`; the order is
Dirt, Snow, Sand, Rock, Grass, Forest, Stones, Gravel per rsf-game `TerrainLook`). Material properties
that are missing read as 0 (Unity `GetFloat`).

Related values from the same pass (`%b18dd7f0`, 0x1870112b0). These confirm FIDELITY.md lines 527-532:
- `Splat{i}_UVMIX` = (UVMIX.x, UVMIX.y, 1/UVMIX.z, 0).
- `Splat{i}_<Biome>Color` and `Splat{i}_<Biome>OverlayColor` get GammaToLinearSpace per rgb channel; alpha is raw.
- `Splat{i}_<Biome>OverlayParam` is set raw.
- After the loop: `_UVMIXMult` = max over splats of x, `_UVMIXStart` = min of y, `_UVMIXDist` = max of z
  (not inverted). `Terrain_WorldToLocal` and `Terrain_Global_WorldToLocal` are set to `Matrix4x4.identity`.

## Evidence

1. Icall slot for `Shader.SetGlobalFloatImpl` = **0x191709128**. To find it, look up the string
   "UnityEngine.Shader::SetGlobalFloatImpl" in GameAssembly.dll (VA 0x18edea7d0). The wrapper
   `Shader::SetGlobalFloatImpl` at 0x18e495790 loads that slot.
2. In `TerrainTexturing.LayerPropID` (il2cpp-types.h), UVMIX = 0, the five biome Colors = 1..5, the five
   OverlayColors = 6..10, the five OverlayParams = 11..15, Metallic = 16, Factor = 17, Falloff = 18,
   SmoothnessMult = 19, SpecularReflectivity = 20 and COUNT = 21.
3. The IDs table `TerrainTexturing+0x68` is `int[21,8]`. It is allocated and filled in `%29c57fca`
   (0x186ffa450), which `%b18dd7f0` calls lazily. Each entry is `PropertyToID(prefix + i + suffix)`.
   I decrypted the literals with the LCG-xor/sub helpers `%2a27ecf9::*` (same algorithm as
   `out/il2cpp/tools/declit.py`; my scratch copy decrypts the same way):
   k 0..15 → `Splat{i}_<EnumName>`, k 16..20 → `_Layer{i}_{Metallic,Factor,Falloff,Smoothness,SpecularReflectivity}`.
4. `%fbfe71b8` (0x187009ed0): the disassembly loop at 0x18700a250..0x18700a43f reads `ids[k,i]` for
   k = 16, 17, 18, 19, 20 (`shl 4`, `imul 0x11`, `*18`, `imul 0x13`, `*20`). For each one it calls
   `Material.GetFloatImpl(M, id)` and then the SetGlobalFloat slot with the **same** id. No arithmetic
   happens between the two calls (only `movaps xmm1, xmm0`).
   `M = [[this+0x30]+0x40]`. `this+0x30` is the TerrainConfig (the same object `%b18dd7f0` calls
   TerrainConfig getters on). TerrainConfig `+0x40` = `Material`, because derived fields start at
   0x20; that layout is checked against the getters `%2927a7c1` → AlbedoArrays `+0x80` and
   `%ca6860e7` → NormalArrays `+0x88`.
   Before the loop: GetFloat/GetTexture/GetColor → SetGlobal pairs on static IDs. Their names come
   from the `TerrainTexturing+%1b2a8f1f` .cctor (0x1870562c0), decrypted: +0x33c `_TerrainParallax`,
   +0x2c0/+0x290 potato detail texture, +0x2d8/+0x2b4 UV scale, +0x8 `_LayerFallback_Albedo`
   (`Material::GetColor` → SetGlobalVector slot 0x1917091e8), +0x10 `_LayerFallback_Metallic`,
   +0xe0 `_LayerFallback_Smoothness`. After the loop: five `_ShoreWetnessLayer_*` →
   `Terrain_ShoreWetnessLayer_*` pairs (inline decrypted literals).
5. Caller: `TerrainTexturing.Update` (0x187009c50). When `%a47e50cc()` returns true or the dirty flag
   is set, it calls `%e4ba25d3` (which calls `%b18dd7f0`, the splat globals) and then `%fbfe71b8`, then
   clears the flag.
6. Decoys: `%f0998424` (0x186ff4140) and `%fd3a0475` (0x187003ba0) are copies of the same code with
   corrupted constants (for example k = 8, 17, 18, 18, 20). `%f0998424`'s only caller, `%063cbff8`, is
   never called itself. So use `%fbfe71b8`. `refs` on the SetGlobalFloat slot names the wrong owner
   for these functions, because Ghidra created them at mid-function addresses; find the owner from
   `find "TerrainTexturing::"` start addresses.

## Differences vs our code

- `tools/shader-oracle/src/refscene/terrain/mod.rs:113`: add `"Metallic"` to the per-layer list.
  The client sets `_Layer{i}_Metallic` from the terrain material. FIDELITY.md:498 notes the grass
  layer's metallic is 0.35, so this is not a no-op.
- `refscene/terrain/mod.rs:106-121`: also set `_LayerFallback_Metallic` and `_LayerFallback_Smoothness`
  (raw floats). Also set `_LayerFallback_Albedo` from the material's serialized colour **without**
  linearising it: the global is the raw value, unlike the terrain material's own uploaded copy.
  Terrain Blend's ps reads all three (`out/oracle/f0/cliff_mid_d/ps.asm`).
- `refscene/terrain/mod.rs:115`: `if let Some(f)` skips properties the material lacks. The client
  always sets them (0 when missing). The result is the same only if an unset global reads 0 in the
  oracle.
- `refscene/terrain/mod.rs:102-105` doc comment: replace "Assumed, not traced … SmoothnessMult …
  (no Metallic)" with a pointer to this report.
- `crates/rsf-game/assets/shaders/rust_surface.wesl:249-251` `terrain_meld`: vanilla feeds the meld the
  terrain material's per-layer metallic. Dropping it diverges from the client. The ΔE preference for
  "metallic 0" in FIDELITY.md:603-605 needs another explanation, so re-test after the reference
  supplies the true globals.
- `crates/rsf-game/src/terrain/config.rs:153-154` linearises `_LayerFallback_Albedo`. That is right for
  the terrain material's own upload. If rsf-game's Terrain Blend meld uses the fallback, it must use
  the raw (unlinearised) value, as the global is.
- `docs/client/FIDELITY.md:598-609`: replace "without Metallic … assumed, not traced" with the five
  traced names (and the fallbacks).

## Open questions

- I did not read the per-layer material values (`_Layer{i}_Metallic` etc. on the 26140533 terrain
  material) in this session; only FIDELITY.md:498 gives one (grass metallic 0.35). Dumping them from
  `TerrainConfig.Material` would show how much restoring metallic changes the meld.
- Why vanilla frames preferred "metallic 0" (FIDELITY.md:603-605) is unresolved. Candidates: the
  meld's metallic or F0 use in the shader differs from our port, or the comparison mixed the
  metallic change with the tinted-F0 change. A per-draw RenderDoc cbuffer read of a vanilla Terrain
  Blend draw (`_Layer4_Metallic` in its constant buffer) would settle what the GPU actually sees.
- I did not separately check `%a47e50cc` (the dirty predicate) or the first-frame path. The globals
  are re-published on every texturing refresh, so their values are static per TerrainConfig.
