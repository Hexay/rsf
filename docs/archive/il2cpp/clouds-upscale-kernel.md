# Cloud temporal upscale and march block mapping (build 26140533)

> Archived 2026-11-24: client-render trace record, idle since Oct 29; cited by rsf-game sources.

How the client's `CloudUpscale` compute kernel works, plus the parts of `CloudMarch` that place
one ray per block per frame. The pseudo-code below is our own restatement. Raw disassembly is in
`out/il2cpp/26140533/trace/clouds/kernels/` (regenerate with
`shader-oracle kernels --shader Cloud --out <dir>`). The C# render function of the upscale pass is
`out/il2cpp/26140533/trace/clouds/up/lambda_0x1839c78f0.c`. Captured constants come from
`out/state/26140533/run2/vanilla-gpu/spawn_square.json` (`compute/CloudUpscale/*`).

## Evidence: names and offsets

Unity strips RDEF, so names come from the kernel's own Unity parameter blob (kernel.rs `cbuffers`,
using `cbVariantIndices`). Inline samplers come from `builtinSamplers`, decoded as in
`refscene/bind.rs::inline_settings`.

| kernel | `$Globals` byte offset → name |
|---|---|
| CloudUpscale | 836 `_OutputImageSize` (float2) · 844 `_SizeDivisor` (int) · 848/852 `_CurrBlockOffsetX/Y` (int) · 856 `_FirstFrame` (int) · 864 `_ReprojectionMatrix` · 928 `_CamProjInv` · 992 `_CamInvViewMatrix` |
| CloudMarch | 968 `_RenderType` · 1064 `_OutputImageSize` · 1072 `_SizeDivisor` · 1076/1080 `_CurrBlockOffsetX/Y` · 1088 `_BlueNoiseOffset` (float2) · 1104 `_CamPos` · 1120 `_CamProjInv` |

CloudUpscale resources:
- t0 `_CloudDepthBuffer`, t1 `_PrevOutputImage`, t2 `_LowResBuffer`, u0 `_OutputImage`.
- s0 = inline state 0x54 (point, clamp U/V/W).
- s1 = inline state 0x55 (bilinear, clamp).
- Thread group 8×8×1.

`_FrameCount` is **not** in the upscale kernel's cbuffer, and the render function never sets it.
It is dead in this build.

CloudMarch resources:
- t3 `_BlueNoise` uses its own texture sampler.
- u0 `_OutputImage` (low-res colour), u1 `_CloudDepthBuffer` (low-res).

## C# side of the upscale pass (render lambda 0x1839c78f0)

Per-camera state `S` is a `ContextContainer` item, class `%8f8d1855…`. The draw pass reads the
same object.

| field | meaning |
|---|---|
| S+0xa4 / S+0x184 | "full" cloud image W/H (`_OutputImageSize`, upscale dispatch) |
| S+0xa0 / S+0x140 | low-res W/H (march dispatch) |
| S+0xa8 | blocks = `_SizeDivisor` |
| S+0x130 | frame index into the 16-entry block-offset table (VolumeClouds static +0xd8; table in `clouds.md`) |
| S+0xec | `_FirstFrame` (bool) |
| S+0xf0 | `_ReprojectionMatrix` |
| S+0xac | `_CamInvViewMatrix` |
| S+0x144 | matrix whose `Inverse` is the upscale's `_CamProjInv` |
| S+0x18 | the march's `_CamProjInv` (used directly) |

The render lambda runs in this order:
1. `SetGlobalTexture(_VolumeCloudTex, upscaled)`.
2. `SetGlobalVector(_CloudTexSize, (1/W, 1/H, W, H))`, using the full cloud size.
3. **If blocks == 1:** assert low-res size == full size, `CopyTexture(lowRes → upscaled)`, and
   return. The kernel does not run.
4. **Otherwise:**
   - `CopyTexture(upscaled → prev)`. The persistent output is snapshotted into
     `_PrevOutputImage`, so the kernel reads last frame's result while it overwrites it.
   - Bind `_OutputImage` = upscaled, `_LowResBuffer`, `_CloudDepthBuffer`, `_PrevOutputImage`.
   - Set the ints `_SizeDivisor`, `_FirstFrame`, and `_CurrBlockOffsetX/Y` = table[S+0x130].x/.y.
     This is the **same** offset the march used this frame.
   - Set the three matrices.
   - Dispatch (W/8+1, H/8+1, 1).

Captured values (run2 spawn_square, 1366×768 screen):
- `_OutputImageSize` = 684×384 and `_SizeDivisor` = 4, so the march is 171×96. The "full" cloud
  image is about half the screen. 683 rounds up to 684, apparently to a multiple of the divisor
  (inferred).
- `_CamInvViewMatrix` = `camera.cameraToWorldMatrix` (view looks down −Z; translation = camera
  position).
- Upscale `_CamProjInv` = inverse of the GPU projection with a y flip and reversed Z
  (`GL.GetGPUProjectionMatrix(proj, true)`).
  - ndc z = 0 maps to view z = −far.
  - z = 1 maps to −near.
  - x scale = screen aspect 1.7786 (1366/768), not the 684/384 texture aspect.
- March `_CamProjInv` = inverse(GPU proj × worldToCamera), translation included.
- `_ReprojectionMatrix` = GPU proj × worldToCamera:
  - Row w = (0, 0, −1, 45): forward depth.
  - Row y = (0, −1, 0, 6.23): the y-flipped GPU convention.
  - The camera was still, so this capture cannot tell whether it is the previous or the current
    frame's matrix. The intent, and the only reading under which the kernel makes sense, is the
    **previous** frame's view-projection. See "Uncertainties".

## CloudUpscale, per full-res texel `p` (uint2)

```
size  = _OutputImageSize                      // float2, full cloud resolution
if any(int2(p) >= int2(size)) return
inv1  = 1 / (size - 1)                        // note: size-1, not size
uv    = p / size + 0.5 * inv1                 // centre uv (slightly off: half-texel uses 1/(size-1))
block = int(div * fract_signed(float(p) / div))   // p mod div, computed in float; div = _SizeDivisor

// view ray from the full-res uv (same construction as the march, but with an inverse *projection*)
n     = uv * 2 - 1
a     = P[0] * n.x + P[1] * (-n.y)            // P = _CamProjInv columns
pFar  = a + P[3];          pFar  /= pFar.w    // ndc z = 0 (reversed Z: far plane)
pNear = a + P[2] + P[3];   pNear /= pNear.w   // ndc z = 1 (near plane)
dirV  = normalize(pFar.xyz - pNear.xyz)       // view-space ray direction

depth = _CloudDepthBuffer.SampleLevel(pointClamp, uv, 0).x   // low-res texel of this block, THIS frame
posV  = dirV * depth                          // depth is metres along the ray from the camera
posW  = V[0]*posV.x + V[1]*posV.y + V[2]*posV.z + V[3]       // V = _CamInvViewMatrix (w = 1)

clip  = R * float4(posW, 1)                   // R = _ReprojectionMatrix; only x, y, w are used
prevUV = float2(clip.x, -clip.y) / clip.w * 0.5 + 0.5

motion = length(prevUV - p * inv1)            // compares against p/(size-1), not uv

reuse = (block != (_CurrBlockOffsetX, _CurrBlockOffsetY)).any   // texel not marched this frame
        && _FirstFrame == 0
        && motion <= 0.15

if reuse:
    if prevUV.x <= 0 || prevUV.y <= 0 || prevUV.x >= 1 || prevUV.y >= 1:
        out = _LowResBuffer.SampleLevel(linearClamp, uv, 0)       // history off-screen: bilinear low-res
    else:
        out = _PrevOutputImage.SampleLevel(linearClamp, prevUV, 0) // reprojected history, bilinear
else:
    out = _LowResBuffer.SampleLevel(pointClamp, uv, 0)            // fresh: this block's marched texel
_OutputImage[p] = out
```

Properties that matter for a port:
- **It is a select, not a blend.**
  - No neighbourhood clamp, no colour-box rejection, no exponential weight.
  - The texel at this frame's block offset always takes the fresh low-res value.
  - Every other texel takes bilinear history at its reprojected uv.
  - Over 16 frames (4×4) every texel is refreshed once, unless the camera is moving.
- **Rejection is motion only.** Reprojected uv that moved more than 0.15 in uv units (15% of the
  image) falls back to the fresh **point** low-res sample. The comparison is against `p/(size-1)`.
- **Off-screen history** (prevUV on or outside the [0,1] border) falls back to the
  **bilinear**-filtered low-res buffer. Contrast the fresh path, which is point.
- **The depth used for reprojection is the current low-res cloud depth at this block**, one
  value per 4×4 block. It is point-sampled, not per-pixel or history depth.
  - The march writes the transmittance-weighted mean hit distance, or 10000 where there are no
    clouds or the ray is below the horizon.
  - Clear sky therefore reprojects at 10 km, which is roughly direction-only reprojection.
- **First frame** (`_FirstFrame` = 1): every texel takes the point low-res sample, so the image
  is blocky for one frame.
- The ray direction is rebuilt per **full-res** texel. Only the depth is per block.
- `block` uses the float path `fract(abs(x)) * sign` then `ftoi`. That is exact for div = 4 (a
  power of two).
- The texture-row convention follows the march: `-n.y` into a y-flipped GPU projection, so the
  view y grows with the texel row. The reprojection uses `-clip.y` to match. Keep both sides
  consistent and it needs no extra flip.

## CloudMarch: block, uv and jitter mapping

Dispatch covers the low-res grid: (lowW/8+1, lowH/8+1), threads `q` (uint2). The kernel has **no
bounds check**. Out-of-range UAV writes are dropped by D3D, so a port needs its own guard.

```
pix = int2(q) * _SizeDivisor + int2(_CurrBlockOffsetX, _CurrBlockOffsetY)  // full-res pixel this ray stands for
uv  = pix / _OutputImageSize + 0.5 / _OutputImageSize                        // _OutputImageSize = FULL cloud size
n   = uv * 2 - 1
dir = _RenderType == 1 ? octahedral(n)
                       : normalize(TOD_World2Sky * normalize(pFar - pNear))  // pFar/pNear as above, with the inverse view-proj
if _RenderType != 1 && dir.y < 0:  colour[q] = 0;  depth[q] = 10000;  return

blue = _BlueNoise.SampleLevel(ownSampler, float2(q) / 32 + _BlueNoiseOffset, 0).x   // LOW-RES thread id, not pix
t    = t_shellBottom + stepLen * blue * sqrt(saturate(dir.y))                     // ray-start jitter
... march ...
colour[q] = (direct, ambient, haze, alpha)
if _RenderType != 1:
    depth[q] = distSum / max(weightSum, 1e-5), or 10000 when that is 0
```

- The ray goes through the **centre of full-res pixel `pix`**, which is the top-left pixel of the
  block plus the offset. It does not go through the centre of the low-res texel. Over the 16-frame
  offset table every full-res pixel centre gets marched.
- The blue-noise coordinate depends only on the low-res id plus the per-frame `_BlueNoiseOffset`.
  The block offset does not enter it.
  - C# gets `_BlueNoiseOffset` from a static float2 helper (`%0bc1d1fe…::fc94a1e5`) once per
    frame. The capture saw (0.315, 0.146), consistent with a random [0,1) pair.
  - The jitter scales with the step length and fades to zero at the horizon (`sqrt(dir.y)`).
- Reflections (`_RenderType` 1) use `_SizeDivisor` = 1 and offset 0, and do not write depth.
- Our port, `rust_clouds_march.wesl::march`, already matches this mapping: `clouds.steps.w` =
  divisor, `clouds.block` = offset, `clouds.output.zw` = blue-noise offset.

## Uncertainties

- **`_ReprojectionMatrix` timing.** The capture had a still camera. The C# writer of S+0xf0 was not
  traced: it is in the obfuscated setup pass `%d08b0290…`, with decoy copies in
  `trace/clouds/setup_d08b.c`. The likely reading is "previous frame's non-jittered GPU proj ×
  worldToCamera, saved before S updates". Verify with a moving-camera capture where
  `_ReprojectionMatrix` ≠ GPU proj × current view.
- **S+0x144.** Assumed to be the GPU projection, because the inverse matches the captured upscale
  `_CamProjInv`. It might instead be a current-frame copy.
- **When `_FirstFrame` is set** (S+0xec). Presumably on history creation or resize. Not traced.
- **The "full" size rule** (683 → 684) is inferred from one capture.
- **`_PrevOutputImage` and `_OutputImage` formats.** Not read from C#. Our side uses rgba16float.
