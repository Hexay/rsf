# Post effects from vanilla's shaders (tier 2)

Bloom, FXAA, sharpen and vignette in rsf-game are drawn with the client's own compiled shaders,
translated when the game starts. No shader code of these effects is ported by hand. Tier 1
(exposure, grading, tone curve: `lighting::post`, docs/client/SKY.md) is unchanged and still ours.

## Architecture

- `crates/rsf-shader-xlate`: install → DXBC → SPIR-V (vkd3d) → WGSL (naga) or SPIR-V passthrough,
  reflected interface, per-user cache. Its README covers vkd3d, fix-ups, bindings, backends, cache.
- `crates/rsf-game/src/post_xlate/`:
  - `chain/`: vanilla's chain as data, one `Step` per fullscreen draw (shader, pass, keywords,
    constants, input and output textures, size). Bevy-free; `shader-oracle` compiles the same files.
  - `settings.rs`: `Bloom` and `SharpenVignette` from the install's Volumes.
  - `load.rs`: off-thread translation of every variant the enabled effects use, plus the dirt texture.
  - `render.rs`: draws the steps in `Core3d` after `RustPost`, before tonemapping.

Order, as `PostFXPass.Record`: colour LUT bake → bloom (prefilter, downsamples, upsamples) →
OverlayUber → FXAA → SharpenAndVignette. Shaders: `Hidden/RustRenderPipeline/Post FX Stack`,
`BRP_Bloom`, `SharpenAndVignette`, loose in `RustClient_Data`.

### Frame textures

`RustPost` has already run: the view's main texture holds our graded frame, its other texture the
scene it read (linear HDR, Unity radiance).

- Bloom on: vanilla's LUT bake and OverlayUber grade the scene themselves and overwrite the main
  texture. Vanilla's uber replaces our grading; it is fed the same grading constants
  (`RustPost`'s uniform under `Post FX Stack`'s names, `chain::grading`) and the same auto-exposure
  multiplier (1x1 `_AutoExposureTex`).
- Bloom off: our matched grading stays; FXAA and SharpenAndVignette read it.
- FXAA and SharpenAndVignette ping-pong the main texture (`post_process_write`); every other step
  draws into a `TextureCache` texture of the main format (Rgba16Float; the camera must be HDR).

Row order: `chain::ROWS_TOP_DOWN`.

### Constants

| Effect | From |
|---|---|
| Bloom | `BRP_Bloom` blended over the scene's global Volumes (`lighting::grade::blend`); the pyramid and uniforms follow `BRP_BloomPass.Record/Render` (`Bloom::plan`). Dirt: the Volume's `dirtTexture` (`rsf_assets::sky::post::load_texture`) with its own sampler settings |
| Grading in the uber | `RustPost`; components we do not blend at neutral (`chain::NEUTRAL_GRADING`); chromatic aberration keyword on at amount 0 |
| FXAA | `CameraBufferSettings.FxaaSettings` initialiser values (`Fxaa::default`), not read from the install |
| Sharpen, vignette | the `SharpenAndVignette` component of the Volume `SharpenAndVignetteOverlay.postVolumeRRP` points at (`rsf_assets::sky::post::sharpen_vignette_volume`); the two flags stand in for the convars that toggle `applySharpen`/`applyVignette` |

## Flags

`--effects bloom,sharpen,vignet,aa` (any subset, or `all`), named after the client's
`effects.bloom`, `effects.sharpen`, `effects.vignet`, `effects.aa`. Default: none, and then
`PostXlatePlugin` registers nothing.

Needs vkd3d the first time a variant is translated (crate README § vkd3d). Backends: Vulkan, or
DX12 with DXC (`dxcompiler.dll` beside the game or `WGPU_DX12_COMPILER=dxc`). DX12 with FXC, a
non-HDR camera, a failed translation or a pipeline that does not validate turn the effects off
with one `post_xlate: effects off: <why>` error; tier 1 output stays.

## Verification

- `shader-oracle xlate-post` (`tools/shader-oracle/src/xlate_post/`): every step of the chain on a
  synthetic HDR scene, original DXBC on D3D11 vs the translation on wgpu, each step fed the
  reference's earlier outputs, plus the whole chain on its own outputs. Covers all bloom passes
  (fast and full), the three FXAA qualities, the three SharpenAndVignette passes; Vulkan WGSL,
  Vulkan passthrough, DX12 + DXC (`RSF_DXC=<dxcompiler.dll>`). Report: `out/post/xlate-post.txt`,
  differences in half-float ulps. Expect bit-exact or 1 ulp; it also checks that the vignette pass
  at intensity 0 returns its input texel for texel (row order).
- `cargo fid-test`: `post_xlate::chain` (pyramid sizes, order, pass indices), `settings`, `Effects`.
- `cargo test -p rsf-shader-xlate --features wgpu`: fix-ups, cache, routing; `tests/install.rs`
  translates real passes (skips without install or vkd3d).
- Screenshot pair: `rsf-game --map <map> --eye -148.8,156.1 --look -300,156.1 --time 17.5
  --frames 300 --screenshot out/post/beach-off.png`, and again with `--effects all`.
- Tier 1 unchanged: `--dump-state` at a vanilla state run's poses (as `client-gate` statediff does)
  with and without the change gives the same statediff counts; the dumps differ only in `t_ms` and
  `rsf:exposure`, which also varies between runs of one binary (the settle is wall-clock).

## Open

Needs a real-client tier-2 capture (RenderDoc, docs/client/FIDELITY-RENDERDOC.md):

- Parameter values at run time: the blended `BRP_Bloom` and `SharpenAndVignette`, `_FXAAConfig` and
  the FXAA quality keyword, and whether biome Volumes change bloom (we blend the scene's raw weights).
- Pass order and presence, and the bloom buffers' format (ours: the main format throughout).
- FXAA's luma: `UberPostPass` sets a property named `_colorGradeLumaEnabledId`, not the
  `_colorGradeLumaEnabled` the shader reads, so the uber pass should never write luma to alpha. We
  follow that (`_colorGradeLumaEnabled` = 0) and run pass `FXAA`, which computes luma; vanilla's
  `keepAlpha` picks between `FXAA` and `FXAA With Luma` and is unconfirmed.
- Lens dirt: orientation, tiling and sampler (`_Bloom_DirtTileOffset` V flip in `Bloom::uber_globals`).
- Vignette centre V flip (only visible off centre; the install's is 0.5, 0.5).
- `Mathf.Log(x, 2)` exactness in `Bloom::plan` (decides the iteration count at power-of-two sizes).

Not done, queue:

- Ambient occlusion (Amplify) and everything on motion vectors (TAA, motion blur): out of this lane.
- Grain, frost, double vision, greyscale, mask: the uber's constants for them are zero.
- GPUs other than the one `xlate-post` ran on (denormals on AMD/Intel), Linux, a live toggle.
- Per-frame cost: bind groups and uniform buffers are rebuilt every frame for every step.
