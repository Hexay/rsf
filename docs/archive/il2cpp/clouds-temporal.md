# VolumeClouds temporal path (client 26140533): sizes, block offsets, blue noise, reprojection

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

Traced in the client IL2CPP (`tools/il2cpp`). Decompiles are in `out/il2cpp/26140533/trace/clouds/`
(`p_*`, `up/*`) and in this session's scratch output (never tracked). Values were cross-checked
against runtime traces `out/il2cpp/26140533/runtime/trace2-20261027c/` (`latest.tsv` and
`snapshot-*.json`, screen 1366×768). Prerequisite reading: `clouds.md`.

## Where the state lives

Each camera has a `VolumeCloudsCameraComponent`. Its OnEnable (0x181c66680) creates a provider,
class `%f0404e49` (a subclass of generic `%0f4228b7<%e38c3576>`), which owns one per-camera state
object of class `%e38c3576`. The draw and upscale RecordRenderGraph functions fetch that object
through a type-keyed dictionary getter (`%18dbf996::8117f015`, 0x187fddc40). Every method on the
provider is called virtually, so it has no direct callers. The methods below were picked because
their state offsets agree with the pass reads and with the captured values. Each has decoy
siblings of the same shape that use other offsets.

State offsets (from the provider writes and the pass reads; the Il2CppInspector header leaves out
the value-type fields):

| off | meaning |
|---|---|
| +0x18 | inverse view-projection = cameraToWorld × inverse(GPUProj); the march `_CamProjInv` |
| +0x58 | current GPU view-projection = GPUProj × worldToCamera |
| +0x98 / +0x138 | RTHandles; +0x138 is the persistent upscaled image (full size) |
| +0xa0 / +0x140 | low-res (march) width / height = full / blocks |
| +0xa4 / +0x184 | full (upscaled) width / height |
| +0xa8 | blocks: 4, or 1 when not temporal |
| +0xac | Camera.cameraToWorldMatrix; the upscale `_CamInvViewMatrix` |
| +0xec | first-frame flag (the constructor sets 1; `_FirstFrame`) |
| +0xf0 | previous GPU view-projection; `_ReprojectionMatrix` |
| +0x130 | frame index into the 16-entry offset table |
| +0x144 | GPUProj = GL.GetGPUProjectionMatrix(camera.nonJitteredProjectionMatrix, true) |

The constructor (0x186ef80b0) sets the matrices to identity and first-frame to 1.

## Per frame

**Pre-render update** (`%f0404e49::dfc109b3`, 0x1825a4990):

1. Returns early when `camera.cameraType == Reflection` (16).
2. If VolumeClouds is disabled (VC+0x1a4 == 0), sets first-frame = 1, releases +0x98/+0x138 and
   stops. Otherwise it continues.
3. Computes +0x144 GPUProj, then +0x58 = GPUProj·V, then +0xac = cameraToWorld, then
   +0x18 = cameraToWorld·GPUProj⁻¹.
4. If first-frame is set, copies +0x58 into +0xf0, so the first frame reprojects with its own VP.
5. Calls the resize (`08690664`, 0x1825a1e60), which reallocates +0x138 at (W, H) if needed and
   stores +0xa4 = W and +0x184 = H.
6. Sets blocks = 4 if `VolumeClouds.7783fb9b()`, else 1. Then low = (W / blocks, H / blocks), as
   integer division, which is exact because W and H are multiples of 4.

**Post-render** (`%f0404e49::51844fd0`, 0x1825a4fc0):

- `idx = (idx + 1) % (temporal ? 16 : 1)`
- first-frame = 0
- +0xf0 = +0x58: the current VP becomes next frame's `_ReprojectionMatrix`.

The draw and upscale passes run between these two calls, so both read the same `idx`. The trace
confirms that the march and upscale offsets are identical in every snapshot.

### Full image size (`3dca8681`, 0x1825a3bc0)

1. Source (w, h):
   - When the Rust pipeline flag (`%abbdf588::6807a9cf`) is set: the pipeline camera data's
     (+0x60, +0x64). This is presumably the scaled render size; not confirmed.
   - Otherwise, for the main camera: the PostProcessLayer's size.
   - Otherwise: the camera's pixel size (icalls; assumed pixelWidth/pixelHeight).
2. Clamp each to ≥ 1. Cap the larger axis at 4096, and always recompute the smaller axis from the
   float aspect a = w/h:
   - w > h: h = (int)(w / a)
   - otherwise: w = (int)(h · a)

   This is float32 arithmetic. It gives the identity for common resolutions; check odd ones.
3. Scale by quality, VC+0x1a0 (the same QualityLevel that picks the step counts):
   - Low (1) or Medium (2): ×0.5
   - High (3): ×0.75
   - Ultra (4): ×1

   Scaling uses `ceilf`: the helper 0x1808d6be0 is `roundss` with mode 0xA, i.e. round up.
4. Round each axis up to a multiple of 4: `(x + 3) & ~3`.

The 1366×768 capture is Low: ceil(683) → 684 and 384 → 384, so `_OutputImageSize` = (684, 384).
That matches `_StepCount` 64 = Low. Low-res = (171, 96).

| screen | Low/Med | High | Ultra |
|---|---|---|---|
| 1366×768 | 684×384 | 1028×576 | 1368×768 |
| 1920×1080 | 960×540 | 1440×812 | 1920×1080 |
| 2560×1440 | 1280×720 | 1920×1080 | 2560×1440 |

### Temporal on/off (`VolumeClouds.7783fb9b`, 0x182382ad0)

Temporal (blocks = 4, idx mod 16) requires all three of:

- no screenshot in progress (the `Screenshot` static bool is false);
- the VolumeClouds static bool +0xb08 is false (looks like a debug or force-off switch);
- the client-settings static bool +0x49c (class `%adc2b2d1+%10a64108`) is true.

The settings class is the same one whose +0x4a4 feeds QualityLevel. Otherwise blocks = 1: the
march runs at full size (W, H) and the upscale pass only copies (see below).

## March pass (`VolumeCloudsDrawPass`; record 0x1824478d0, execute 0x182442f30)

Record:

- Copies from the state: `_CamProjInv` = +0x18, `_CamPos` = the camera transform position,
  `_SizeDivisor` = blocks, `_OutputImageSize` sizes, idx, and dispatch sizes.
- Creates two transient textures of size (lowW, lowH) from the pass .cctor descs (0x182440450):
  - output (static +0x4a8): GraphicsFormat 48 = RGBA16F, point, UAV
  - `_CloudDepthBuffer` (static +0x0): 49 = R32F, point, UAV

  The filter/wrap decode assumes Unity 6 TextureDesc field order.

Execute, for the main camera:

| parameter | value |
|---|---|
| `_OutputImage` | low-res target |
| `_CloudDepthBuffer` | low-res depth |
| `_BlueNoise` | VC+0x1b8 |
| `_BlueNoiseOffset` | see below |
| `_CamPos` | camera position |
| `_CamProjInv` | inverse view-projection (+0x18) |
| `_RenderType` | 0 |
| `_OutputImageSize` | (W, H, 0, 0), the **full** upscaled size, not the low-res size |
| `_SizeDivisor` | blocks |
| `_CurrBlockOffsetX/Y` | table[idx] (`clouds.md` lists the table); 0 when blocks < 2 or reflection |
| dispatch | (lowW/8 + 1, lowH/8 + 1, 1); 22×13 at 1366×768 |

- **Reflection draws:** `_RenderType` = 1, `_SizeDivisor` = 1, offsets 0, no depth buffer, 17×17
  groups into a 128² RGBA16F target (static +0x630 desc, size from static +0x968 = 128).
- **`_FrameCount`:** no uploader in either pass, and it is absent from the runtime traces.

### `_BlueNoiseOffset` (`%0bc1d1fe::fc94a1e5`, 0x18244fbc0)

- The state is a static uint (pass static +0x960 → +0x10), seeded once in the pass .cctor with
  `Random.Range(1, int.MaxValue)`.
- Each call steps xorshift32 twice: `s ^= s<<13; s ^= s>>17; s ^= s<<5`.
- It returns (s₁·2⁻³², s₂·2⁻³²), each a uint→float conversion, so both values are in [0, 1).
- It is called once per draw execute, which covers main and reflection draws but not the shadow
  pass.
- The sequence is random per client launch, so it cannot be reproduced. The captured values
  (0.5506, 0.7503) etc. are just samples from it.

## Upscale pass ("Volume Clouds Upscale"; class `%45474d2a`; record 0x1839bda20, execute 0x1839c4480)

Record:

- Imports state +0x138 as the upscaled image (persistent, W×H).
- If blocks ≥ 2, creates a transient W×H "prev" texture with the same desc (upscale .cctor
  0x1839c26e0, static +0x80: RGBA16F, point, UAV).

Execute:

1. Global `_VolumeCloudTex` = upscaled image. Global `_CloudTexSize` = (1/W, 1/H, W, H); the trace
   shows (0.001462, 0.002604, 684, 384).
2. If blocks == 1: CopyTexture low-res → upscaled, and stop (asserts low == full).
3. Otherwise:
   - CopyTexture upscaled → prev, so `_PrevOutputImage` holds last frame's result.
   - Then the kernel at VC+0x1f8 on compute VC+0x180 runs with the parameters below.

| parameter | value |
|---|---|
| `_OutputImage` | upscaled (written in place) |
| `_OutputImageSize` | (W, H) |
| `_LowResBuffer` | low-res march output |
| `_CloudDepthBuffer` | low-res depth |
| `_PrevOutputImage` | prev |
| `_SizeDivisor` | blocks |
| `_FirstFrame` | +0xec (int) |
| `_CurrBlockOffsetX/Y` | table[idx] |
| `_ReprojectionMatrix` | +0xf0, the previous frame's GPUProj·V (world → previous clip) |
| `_CamProjInv` | inverse(+0x144), the inverse GPU projection only (clip → view) |
| `_CamInvViewMatrix` | +0xac (cameraToWorld, OpenGL convention: −Z forward) |
| dispatch | (W/8 + 1, H/8 + 1, 1); 86×49 at 1366×768 |

**Matrix check against the trace:**

- The upscale `_CamProjInv` = [1.7786, 0, 0, 0 | 0, −1, 0, 0 | 0, 0, 0, 19.999 | 0, 0, −1,
  0.000819] (columns). That is the inverse of a Y-flipped, reversed-Z GPU projection with n ≈ 0.05.
- The march `_CamProjInv` equals `_CamInvViewMatrix` × that matrix, column for column.
- `_ReprojectionMatrix` with a static camera equals GPUProj × worldToCamera. The checked cases are
  column 2 = (0.5622, 0, 0, 0) and translation (−6.81, 20.57, 0.0491, 21.89) for camera
  (20.01, 22.40, 12.12).

## Deltas vs our port (`crates/rsf-game/src/sky/clouds`)

> Ported 2026-10-28 (`temporal.rs`, `rust_clouds_upscale.wesl`): items 1-3 and 5 are done, with
> temporal on in every run including fidelity ones (vanilla's state captures ran temporal). The
> state diff of `out/state/26140533/run2` beach scenes then shows no open cloud values.

1. **Size.** `march_divisor` (`mod.rs`) is floor(vp / 2), or 1 in fidelity runs. Vanilla uses
   ceil(vp × {0.5, 0.75, 1} by quality), then rounds up to a multiple of 4, with a 4096 cap and the
   aspect recompute. For Low at 1366×768 the full image is 684×384, not 683×384.
2. **Temporal path is missing.** We march every pixel of the full image. Vanilla marches
   (W/4)×(H/4), one texel per 4×4 block at `table[idx]`, and needs an upscale kernel plus
   persistent history. That kernel's maths is shader-side (the client's "Volume Clouds Upscale"
   compute, DXBC) and was not traced here.
3. **Uniforms.** `globals.rs` puts `_SizeDivisor` 1, `_BlueNoiseOffset` 0 and
   `_OutputImageSize` = our march size. For the temporal path:
   - `_SizeDivisor` = 4 and `_OutputImageSize` = the full size on both kernels;
   - per-frame offsets and `_BlueNoiseOffset` = the xorshift pair;
   - the upscale-only set: `_ReprojectionMatrix`, `_FirstFrame`, inverse projection,
     `_CamInvViewMatrix`.

   `uniform.rs` already carries `block` and `steps.w`.
4. **Dispatch.** `bind.rs::groups` uses div_ceil(n, 8). Vanilla uses n/8 + 1, which adds one
   extra row/column of groups when n % 8 == 0 (harmless if the kernel bounds-checks).
5. **Composite input.** Vanilla binds the full-size upscaled image as `_VolumeCloudTex` and sets
   `_CloudTexSize`. Its RT desc is point-filtered; whether the composite samples with its own
   linear sampler is not known.
6. **Fidelity runs.** These can stay non-temporal: blocks = 1 marches at (W, H) with offsets 0,
   which is vanilla's own screenshot path. Use vanilla's (W, H) rule and `_BlueNoiseOffset` pinned
   to the captured value, since the live one is unseeded random.

## Open questions

- Which client convar or setting is static +0x49c (temporal on/off), and which is VolumeClouds
  static +0xb08.
- What the pipeline camera data's (+0x60, +0x64) and the PostProcessLayer sizes are (render-scale
  or DLSS/FSR input size?). With render scale 1 they should equal the screen size.
- Whether a resize resets history. The realloc path (`778c63f6`) does not visibly set first-frame.
- The upscale and march kernels' use of the offsets, `_FirstFrame` and the reprojection (DXBC).
  The draw-execute count exceeds the upscale count in the trace (8940 vs 8554), which is
  consistent with extra reflection draws; not verified.
- The provider methods are virtual with decoy twins. The two picked here are the ones whose
  offsets match the pass reads and the captured matrices.
