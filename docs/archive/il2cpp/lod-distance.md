# LOD switch distances: mesh.quality, tree.quality, lodbias (client 26140533 IL2CPP)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Traced with `tools/il2cpp/decomp.py` plus capstone disassembly. Decompiles and helper scripts are in
`out/il2cpp/26140533/trace/lod/` (untracked): `gadis.py` disassembles with names, `litwin.py`
decrypts the ConsoleGen literals in a VA window, and `statoff.py` maps static-field offsets per
referencing function. Ghidra's C for the GetLOD overrides loses the return value, so every formula
below was read from the disassembly.

## Summary

- **mesh.quality** (default 100, setter clamps to [0, 1000]) gives `q = mesh.quality / 100`.
  `MeshLOD` and `RendererLOD` multiply each state's `distance` by `q` on the CPU path:
  - States 0 and 1 use the bare `q`, even below 1.
  - States >= 2 that have a mesh use `max(1, q)`.
  - A state with no mesh (the cull state) uses `max(1, q)`.
  - The threshold is capped at 500 m.
- **harbor_2 wall, user cfg (mesh.quality 11):**
  - LOD1 starts at 35 * 0.11 = **3.85 m**, which matches the observed LOD1 at 4.5–9.6 m.
  - The cull state stays at 300 m, because `max(1, 0.11) = 1`.
  - LOD0's threshold drops to 0.11 m. State 0 is also the fallback, so this has no effect.
- **graphics.lodbias** is `QualitySettings.lodBias` (clamped to 0.5–5). None of Rust's LOD
  components read it. It only affects Unity `LODGroup`s (native screen-relative-height LOD).
- **No FOV or zoom term.** Distance is plain camera-position to transform-position, with no bounds
  centre (TreeLOD and LODMasterMesh are the exceptions, see below). The FOV constants in `LODUtil`
  are used only by `RelativeHeightToDistance`.
- The user's cfg has `indirect_instancing.enabled False`, so the CPU path applies. The GPU
  `SIMD_LODJob` path uses a different factor (§ Instanced path).

## Convars → components

| convar | static | default | feeds |
|---|---|---|---|
| `mesh.quality` | `%7acc3b99+%631cc3b1` +0x04 f32 (TI slot 0x191217258) | 100 | MeshLOD, RendererLOD, MeshCull, LODMasterMesh, SIMD_LODJob (also CoverageQueryFlare, ReflectionPlane, StringLights, NotifyLOD, DecalCull: not traced) |
| `mesh.reducebonecountonlowlod` | same class +0x23 bool | true | SkinnedMultiMesh |
| `tree.quality` | `%0fecc85f+%1e1d2dad` +0x30 f32 (TI 0x1911c0628) | 100 | TreeLOD |
| `tree.meshes` | same class +0x20 i32 | 100 | LODGrid / MeshTreeLOD (count cap, not traced) |
| `graphics.hlod` | `%adc2b2d1` statics +0x312 bool (TI 0x1911f03e0) | — | LODMasterMesh enable |
| `graphics.lodbias` | `QualitySettings.lodBias` | 1 | Unity LODGroup only |
| `grass.quality`, `grass.distance` | see `grass.md` | 100 / 100 | FoliageGrid: `_quality = distance * (0.5 + 0.5 * saturate(q / 100))` |

The convar names come from decrypting the ConsoleGen registration (`%07da0f8d` cctor body, fn
0x182733f90). Name/parent/fullname/description literals precede each command's delegates:
`mesh.quality` at 0x1828dc1ad–0x1828dc340, `tree.quality` at 0x18297c00a. The mesh.quality
setter is ConsoleGen lambda `b__2_1634` (0x18270d2d0) and its getter is `b__2_1633`. The setter
clamps the value to [0, 1000] and writes +0x04. On a change it calls `LODGrid.%001cb68f` (refresh
all LODs), `ClientIOLine.%5c5eccaa` and `StringLights.%587be7b7`. The class cctor
(0x183b20700) sets +0x04 = 100.0 and +0x23 = true. tree class cctor 0x1860b4e20: +0x30 = 100.0,
+0x20 = 100.

Il2CppInspector's `StaticFields` structs for these classes are wrong (all bools). Trust the
offsets from the disassembly instead.

## Per-frame flow (CPU path)

`LODComponent.ChangeLOD` (0x1871277a0):
1. `d = LODComponent.%175c1c14()` (the distance).
2. If `this+0x4c == 0` and `this+0x5c == 0`, then `lod = vtable[GetLOD](d)` (Il2CppClass+0x408,
   C#-vtable slot 45, override name `%cf0ff023`) and `vtable[SetLOD](lod)` (+0x718, `%8b7b65c5`).

### Distance: `LODComponent.%175c1c14` (0x1871290e0)

1. If env mode (`this+0x48`) == 1 (underground) and `MainCamera.%236dd4a7(1)` is false → 1000.
2. A virtual custom-distance hook (`%0749c0ca`, +0x6d8) may return its own distance:
   - The base returns false.
   - TreeLOD and LODMasterMesh override it (below).
3. If a LOD cell is assigned (`this+0x40`) → `%1ac42a40.%175c1c14(cell, transform, mode)`:
   - It returns `cell+0x34` when `cell+0x34 > 2 * cell+0x30`.
   - Otherwise it returns the exact `GetDistance(transform.position)`.
   - The cell fields are unidentified (see open questions).
4. Otherwise `d = LODUtil.GetDistance(transform, mode) * k`:
   - `k = 0.25` when the object is MeshLOD, RendererLOD, StagedRendererLOD or MeshCull and
     `DeepSeaManager.%89eb3c68(transform.position)` (inside the deep sea).
   - Otherwise `k = 1`.

`LODUtil.GetDistance(Transform, mode)` (0x1860d5580) calls the Vector3 overload (0x1860d21e0)
with `transform.position` (the pivot, not the bounds):
- If there is no main camera → 1000.
- `cam = MainCamera.%30b18bf6()` (camera position) and `d = Internal(cam, pos, mode)`.
- If the local-player object (`%e20d1c23.%b772c239()`) exists and its position is more than
  30 m from `cam` (`FarCameraDistance`), then `d = min(d, Internal(playerPos, pos, mode))`.
- `Internal` (0x1860d3e60) depends on `mode`:
  - 0 XYZ → `|cam - pos|`
  - 1 XZ → 2D distance
  - 2 Y → `|dy|`
  - anything else → 1000
- No FOV term and no squared distances.

### GetLOD overrides (`%cf0ff023`)

All of them return the highest state index `i` whose threshold the distance has reached, scanning
`i = n-1 … 0`, and return 0 when none matches. If `this+0x4c != 0`, `d` is replaced by FLT_MAX.

`clamp500(x) = min(500, x)` (inlined `LODUtil.VerifyDistance`). `q = mesh.quality / 100`,
`t = tree.quality / 100`.

- **MeshLOD** 0x1816b62c0:
  - `f = q` if `States[i].mesh` is alive and (`q >= 1` or `i <= 1`).
  - `f = max(1, q)` if `States[i].mesh` is alive and `i >= 2`.
  - `f = max(1, q)` if `States[i].mesh` is null (the cull state).
  - Switch when `d >= clamp500(f * States[i].distance)`.
- **RendererLOD** 0x183316900:
  - "Empty" state = `State.%062d4272` (0x183321cd0): renderer null and `stateMesh` null.
  - Empty state: `f = max(1, q)`.
  - Otherwise: `f = max(minDistanceMultiplier, q)` (minDistanceMultiplier is `this+0xd0`), then
    `f = 1` if `f < 1` and `i >= 2`.
  - Switch when `d >= clamp500(f * State.distance)`.
- **TreeLOD** 0x184074350:
  - Renderer alive and not `isImpostor` (`state+0x2c`): `f = t`, then 1 if `t < 1` and `i >= 2`.
  - Otherwise (impostor or no renderer): `f = max(0.5, t)`. The floor is 0.5, not 1.
  - Switch when `d >= clamp500(f * distance)`.
  - The getters are `%0fecc85f.%f69f8156` (0x1860b4850, = t) and `%a649e48b` (0x1860b38a0,
    = max(0.5, t)).
  - Distance: if `GetClosestPointOnBounds` (`this+0x90`) is set and `States[0].renderer` is valid,
    the custom hook (0x184072900) measures camera → `renderer.bounds.ClosestPoint(cam)`.
- **MeshCull** 0x186344400: `lod = d >= clamp500(max(1, q) * Distance) ? 1 : 0`. The cull
  distance only ever grows with mesh.quality.
- **GameObjectLOD** 0x181b80330: `lod = d >= clamp500(Distance) ? 1 : 0`. No convar scaling.
- **LODMasterMesh (HLOD)** 0x1811f3ff0:
  - If `graphics.hlod` (`%adc2b2d1.%5acfa1e0`, 0x183167b70, which also checks a second static
    flag, probably indirect instancing off) and `!Block`: `lod = d >= clamp500(max(1, q) *
    Distance) ? 1 : 0`.
  - Otherwise 0.
  - Distance comes from the custom hook (0x1811f1ca0): the camera position goes through an
    inverse-transform icall, is tested against `MeshBounds` (`this+0xa4`), and the distance is
    taken to the closest point. Only partly read.

The helper getters on `%7acc3b99` are `%f69f8156` 0x183b18090 (= q) and `%a649e48b` 0x183b18140
(= max(1, q)). Many same-shaped `%7acc3b99` methods with odd constants (−1.366, 0.2597, …) have no
callers. They are decoys.

### Worked numbers (user cfg: mesh.quality 11, tree.quality 103)

- MeshLOD/RendererLOD states {1 m, 35 m, 300 m (no mesh)}:
  - LOD0 below 3.85 m.
  - LOD1 from 3.85 m.
  - Culled from 300 m.
- Any third mesh state (`i >= 2`) keeps its authored distance, because `max(1, 0.11) = 1`.
- MeshCull and HLOD distances are unchanged at quality <= 100.
- TreeLOD mesh states scale by 1.03 and impostor states by 1.03.

## Instanced path (`indirect_instancing.enabled True` only)

`SIMD_LODJob` ctor (0x184ad54b0) and Execute (0x184ad51b0):
- `one_over_quality = 1 / max(0.5, q)` and `max_distance = camera.<float icall>` (likely
  farClipPlane).
- Per instance: `s = |cam - instPos| * one_over_quality`, visible iff
  `min_d <= s < min(max_distance, max_d)`.
- Here the quality floor is 0.5, so `q = 0.11` doubles distances instead of scaling them by 9×.
- The per-instance `min_distances`/`max_distances` arrays are filled elsewhere (not traced).

## Open questions

- `%1ac42a40` (LOD cell, `LODComponent+0x40`): what `cell+0x30` and `cell+0x34` are. Probably
  the cell size and the cached camera→cell distance, with the far-cell shortcut skipping the
  deep-sea 0.25 factor. Its fill path is not traced.
- The exact rule for which objects get a cell (the virtual at Transform vtable +0x138 gates it).
- The ChangeLOD gate flags `this+0x4c` / `this+0x5c`. GetLOD's own `this+0x4c → FLT_MAX` branch
  is unreachable from ChangeLOD, so another caller exists.
- The `SIMD_LODJob` `max_distance` icall (slot 0x191707b70) is assumed to be `farClipPlane`.
  The min/max array fill is unread.
- The LODMasterMesh custom distance (inside-bounds case) is only partly read.
- `mesh.quality` readers in CoverageQueryFlare, ReflectionPlane, DecalCull, NotifyLOD,
  StringLights and `%98b54fd8` are not traced. `decor.quality` and `terrain.quality` are not
  traced. `tree.meshes` use is not traced.
- Static reading only. Confirm with a runtime trace: the LOD index on a harbor wall vs distance
  at mesh.quality 11.
