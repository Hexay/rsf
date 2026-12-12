# External tools to shorten the client port (2026-12-12)

Question: which existing tools, libraries or techniques finish `rsf-game` faster than hand-porting.
Client 26140533, Unity 6000.3, Bevy 0.20.0 / wgpu 30.0.1 (`Cargo.lock`). Web claims were read on the
linked primary pages this session unless tagged **(unverified)** or **(inferred)**. No EAC
circumvention was researched; every in-process tool below needs the EAC-less `RustClient.exe` launch
this project already uses for RenderDoc/frida.

## 0. Local facts that decide most of this (measured this session)

| Fact | Evidence |
|---|---|
| Client metadata is **v39** | `out/il2cpp/26140533/global-metadata.dat` header `fab11baf 00000027` |
| 268,598 of 284,059 `Assembly-CSharp` methods have hashed names (95%); same for `Rust.Data` (162,652/163,166), `firstpass` (78,280/80,691), `Rust.UI` (2,694/3,002), `Facepunch.Flexbox` (1,027/1,093), `Rust.RenderPipeline` (6,047/6,309) | `inspector/methodDefinitions.tsv`, `%<40 hex>(` |
| Unity's own assemblies are **not** hashed: `UnityEngine.UI` 0/1,888, `Unity.TextMeshPro` 0/1,637, `UIElementsModule` 0/10,327, `RenderPipelines.Core.Runtime` 0/4,483 | same file |
| The **server ships unobfuscated managed copies** of client-side UI code: `Rust.UI.dll` (435 KB, 97 classes), `Facepunch.Flexbox.dll` (18), `Unity.TextMeshPro.dll`, `UnityEngine.UI.dll`, `UIEffect.dll`, `LeTai.TrueShadow.dll`, `Coffee.UIParticle.dll`, `Assembly-CSharp-firstpass.dll` (423), `Rust.Workshop.dll` (72), `Unity.RenderPipelines.Core.Runtime.dll` | `C:/rust-builds/289-26139947/RustDedicated_Data/Managed` (256 DLLs), `ilspycmd -l c` |
| `out/decomp/26139947/src` covers only Assembly-CSharp, Facepunch.{Console,Network,Raknet,Rcon,SteamNetworking,System,UnityEngine}, Rust.{Data,Global,Harmony,World} | directory listing |
| Cpp2IL `2022.1.0-pre-release.21` is installed (`out/tools/cpp2il`); its ISIL dump is partial (521 files, `out/il2cpp/isil`) | listing, `research/14-client-benchmark-scenes.md:59` |
| Third-party UI libs in the client with public sources: UIEffect, UIParticle (mob-sakai), RTLTMPro, UniTask, ZString, TrueShadow (paid asset) | assembly list |

Consequence: generic "IL2CPP to C#" tools gain little on Facepunch's own code (hashed names, decoy
methods, encrypted literals: `docs/archive/il2cpp/interpolation.md` § Method). The cheap wins are
(a) code that exists unobfuscated elsewhere and (b) not porting code at all (run vanilla's shaders).

## 1. Ranked top 5

| # | Candidate | Saves (estimate) | First experiment (<= 1 day) | Kills it |
|---|---|---|---|---|
| 1 | **Translate vanilla DXBC instead of hand-porting**: DXBC → SPIR-V (vkd3d-shader) → (a) wgpu passthrough at load, or (b) offline WGSL/GLSL draft per variant (§3) | (a) removes most per-shader WGSL work for the material long tail and post passes; what stays is binding/cbuffer/vertex-layout plumbing the shader-oracle already solved on D3D11. Weeks to months. (b) alone: a mechanically exact draft per variant, perhaps half of each port | `rsf-shader-dump --extract "Rust/Standard"` G-buffer VS+PS → `vkd3d-compiler` → `spirv-val` → `naga` and `tint --format wgsl`. Then a standalone wgpu 30 Vulkan test: one mesh, oracle's cbuffer bytes, `create_shader_module_passthrough`; diff against `shader-oracle` output | SPIR-V fails validation on Rust's shaders; passthrough image differs from the oracle for reasons other than bindings / Y flip; user rejects Vulkan-only |
| 2 | **Decompile the server-shipped managed UI/third-party DLLs** (`Rust.UI`, `Facepunch.Flexbox`, `Unity.TextMeshPro`, `UnityEngine.UI`, UIEffect, TrueShadow, UIParticle, firstpass, Workshop, SRP Core) with the pinned `ilspycmd`; they also serve as a **name dictionary** for the hashed client methods | UI framework layer becomes a C# → Rust port (as the server is) instead of Ghidra C. Weeks | `ilspycmd -p` each DLL into `out/decomp/26139947/`; count non-empty method bodies in `Rust.UI`; pick `Rust.UI.RustButton`, match its methods to the client's hashed ones by signature + field access | Bodies are stripped (throw/empty) on the server build |
| 3 | **frida-il2cpp-bridge on top of the existing tracer** for generic live-state dumps (Animator, bone TRS, RectTransform corners, `ParticleSystem.GetParticles` after seeded `Simulate`) (§6) | Ground truth for animation, UI layout and particles without one hand-resolved icall per getter. Days per subsystem, repeatedly | Load the bridge in the tracer's session on the main menu; enumerate `Animator` and `RectTransform` instances; dump `GetWorldCorners` of the menu tree and one animal's state hash + normalized time | Bridge fails on this client (Windows is "supported but may break") or its class lookup trips on hashed names |
| 4 | **Bulk lift of client-only classes with a calibrated LLM pipeline**: Ghidra C (existing server) + inspector field types + `declit` literals → C#-like source, scored against the server's real C# on classes present in both (§2) | Agents port from readable pseudo-C# for viewmodel/effects/HUD logic. Uncertain: 2x on those ports if accuracy holds, nothing if it does not | 20 classes that exist in both builds: lift from the client binary, diff against `ilspycmd` source, report per-method semantic match rate. Same set through Cpp2IL nightly's Decompiler | Match rate below ~70%, or decoys cannot be separated from real methods automatically |
| 5 | **Seeded-simulation oracles for native Unity systems** (Shuriken, Mecanim humanoid): drive vanilla with fixed seeds/clocks and diff arrays, with three.quarks and Unity's Mecanim write-up as the reference model (§4) | Turns two "no source exists" subsystems into test-driven ports. Weeks of guesswork | Humanoid: dump the 62 human-bone local rotations of `player_model` at 5 pinned clip times via #3; implement `m_Human` pre/post-rotation decode; compare. Particles: one campfire system, `useAutoRandomSeed=false`, `Simulate(1.0)`, `GetParticles` | Unity's runtime results are not reproducible run to run under those settings |

Honourable mention (hours, not weeks): add NVIDIA FLIP as a perceptual metric next to SSIM/ΔE (§6).

## 2. IL2CPP → readable code

| Tool | What it yields | Maintenance / licence | v39 (6000.3) | Fit here |
|---|---|---|---|---|
| [Il2CppInspectorRedux](https://github.com/LukeFZ/Il2CppInspectorRedux) | C# stubs, C++ scaffolding, IDA/Ghidra/Binary Ninja scripts, JSON address map | 1,429 commits; AGPLv3 | README: 29…39 and 104…110, up to 6000.7.0a3 "Working" | Already in use (legacy CLI). Its IDA and Binary Ninja scripts are the upgrade path if a better decompiler is bought |
| [Cpp2IL](https://github.com/SamboyCoding/Cpp2IL) | Dummy DLLs, diffable C#, ISIL, CFG `.dot`, `dll_il_recovery`; nightly has a "Decompiler" (IL cleaned for ILSpy) | MIT; `development` last commits 2026-11-28; Decompiler commits 2026-08-02…09 (virtual/interface calls, generics/RGCTX, struct returns, boolean folding, x86 division) | pre-release.21 adds 35/38/39/104-106 | Installed release predates the Decompiler work. README still calls the CIL "pretty messy". Worth one nightly run inside experiment #4 |
| [AssetRipper](https://github.com/AssetRipper/AssetRipper) premium "IL2CPP traditional decompilation" | Method bodies in exported scripts | GPL-3.0; premium via Patreon | Unity 3.5 – 6000.4 claimed | Its own docs put success at 10–20% of methods on x86 (search snippet of the Premium Features page; the page itself returned 404 to the fetcher). Not worth paying for |
| [Il2CppDumper](https://github.com/Perfare/Il2CppDumper) | `dump.cs`, `script.json`, headers | README: Unity 5.3 – 2022.2 | Fails: [issue #892](https://github.com/Perfare/il2cppDumper/issues/892) "not a supported version[39]". A `roytu` fork branch `v39` is reported **(unverified)** | Dead end; Redux covers it |
| [il2cpp_dumper](https://docs.rs/crate/il2cpp_dumper/latest) (Rust crate, [repo](https://github.com/rodroidmods/il2cpp-dumper-rs)) | `dump.cs`, `script.json`, `il2cpp.h`, DummyDLL, "pre-alpha C# decompiler" pseudocode | 8.5.0, 2026-11-03; MIT | v16–v39 + 104–108 (crate docs' claim) | Only interesting as a Rust library if we want metadata parsing in-process; no advantage over Redux today |
| [r2unity](https://awesome.ecosyste.ms/projects/github.com%2Fradareorg%2Fr2unity) | radare2 plugin, metadata v24.1–v39 | radareorg | claimed | No gain over Ghidra setup |
| [Il2CppInterop](https://github.com/BepInEx/Il2CppInterop) / BepInEx 6 | .NET proxy assemblies (from Cpp2IL output) + CoreCLR in the game process | NuGet 1.5.3; BepInEx BE 6.0.788 seen | **(unverified)** for 6000.3; one UnityExplorer fork states IL2CPP on new Unity "not planned" | Heavier than frida and proxies would carry hashed names. Skip unless frida-il2cpp-bridge fails |
| [jakzo/Il2CppDecompiler](https://github.com/jakzo/Il2CppDecompiler) | Ghidra script sending pseudo-C to GPT-4 | 4 commits, "unfinished" | n/a | Idea only; our Ghidra server + agents already do this per function |
| [LLM4Decompile](https://github.com/albertan017/LLM4Decompile) | Model refining Ghidra pseudo-C into C | Research code | n/a (Linux x86_64, C) | Not applicable to IL2CPP/C# |
| IDA Pro / Binary Ninja | Better x64 pseudo-C than Ghidra on MSVC code | Commercial | via Redux scripts | Quality gain is real but unmeasured here; only worth it if experiment #4 shows Ghidra output is the bottleneck |

**Technique: server-anchored name recovery (experiment #4).** Types and fields are clear on the
client; only method names are hashed. For a class present in both builds, the server C# gives real
names, signatures and bodies; match client methods by (parameter types, return type, fields
touched, callees, vtable slot). That yields names for shared code and a labelled evaluation set for
any lifter. Also test once whether `%<sha1>` is a plain SHA-1 of a guessable string (name,
`Type.Name`, with assembly): `sha1("Update")` = `fb91e24f…` is absent from the table, so a bare
method name is not it; salted variants are untested.

**Older Mono client.** The client moved to IL2CPP with the Transport Helicopter update
([changelist 3837](https://rust.facepunch.com/changelist/3837), live 2019-09-05, Unity 2019.2). A
pre-2019 managed client is seven years of drift from current UI/viewmodel code and predates RRP;
useful at most to learn the intent of a long-lived class. Staging and aux client branches are
IL2CPP as well. Low value.

## 3. Shader translation

### What exists

| Tool | Does | Status / licence | Notes for us |
|---|---|---|---|
| vkd3d-shader (`vkd3d-compiler`), [WineHQ vkd3d](https://gitlab.winehq.org/wine/vkd3d) | DXBC (TPF, SM4/5) → SPIR-V; experimental GLSL and MSL targets; D3D asm | vkd3d 2.0 2026-05-21, 2.1 2026-08-24, 2.2 2026-11-23 (wine-announce via Phoronix); LGPL | C API. `vkd3d_shader_interface_info` maps each DXBC register to (set, binding), with combined-sampler and push-constant options; without it resources get sequential bindings. Best front end for both paths below |
| [dxbc-spirv](https://github.com/doitsujin/dxbc-spirv) | SSA IR for SM <= 5.1, lowered to SPIR-V | MIT, 1,108 commits; DXVK's compiler since [DXVK 3.0](https://github.com/doitsujin/dxvk/releases) (25 Jun; latest 3.2.1, 08 Dec) | Emits **SPIR-V 1.6 only**; README calls the standalone `dxbc_compiler` a debug/validation aid and expects users to write their own lowering passes. More work to embed than vkd3d-shader; older Tint readers reject SPIR-V > 1.3 |
| naga `spv-in` → `wgsl-out` (in tree, naga 30) | SPIR-V → WGSL | Part of wgpu | Free to try; rejects some valid SPIR-V (a [spirv-webgpu-transform](https://docs.rs/crate/spirv-webgpu-transform/latest) crate exists to massage inputs) |
| Tint (`tint --format wgsl a.spv`), [Dawn](https://dawn.googlesource.com/dawn) | SPIR-V → WGSL | Google, active | Second opinion when naga rejects a module; older README limits input to the Vulkan 1.1 environment |
| SPIRV-Cross | SPIR-V → GLSL/HLSL/MSL (no WGSL) | Khronos | Most readable output for a human/agent port |
| [3Dmigoto `cmd_Decompiler`](https://github.com/bo3b/3Dmigoto/releases) | DXBC → HLSL | Release 1.2.73 ships it; licence and output quality **(unverified)** | Leans on reflection data Unity strips; expect unnamed `cb0[n]` output |
| [HLSLcc](https://github.com/Unity-Technologies/HLSLcc) | DXBC → GLSL / Vulkan GLSL / Metal (Unity's own cross-compiler) | MIT, 32 commits, dormant | Whether it copes without RDEF is **(unverified)** |
| AssetRipper premium shader decompiler | ShaderLab + HLSL per variant | Experimental; DirectX only on Windows (search snippet) | Paid, experimental, and we already extract variants |
| [XenosRecomp](https://github.com/hedge-dev/XenosRecomp) (Unleashed Recompiled) | Xbox 360 shaders → HLSL → DXIL/SPIR-V, ahead of time, cache keyed by XXH3 | MIT; "do not expect it to work out of the box" | Prior art for the pattern: translate once, cache by bytecode hash |

### Can rsf-game load vanilla DXBC directly?

Yes on Vulkan, with plumbing; no on DX12 without bytecode patching.

- wgpu 30 has `Features::PASSTHROUGH_SHADERS` ("creating shaders from passthrough with reflection
  info (unsafe)", listed for Vulkan, DX12, Metal, WebGPU) and
  `unsafe Device::create_shader_module_passthrough`
  ([Features](https://docs.rs/wgpu/30.0.1/wgpu/struct.Features.html),
  [Device](https://docs.rs/wgpu/30.0.1/wgpu/struct.Device.html)). The descriptor takes `spirv`,
  `dxil`, `hlsl`, `msl`, `metallib`, `glsl`, `wgsl` plus an entry-point list (required since v30,
  [changelog](https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md)); docs warn "you shouldn't
  expect this to work with bindings except on SPIR-V, and even on SPIR-V there will be some
  caveats". Latest wgpu is 31.0.1 (2026-12-04); Bevy 0.20 pins 30.
- **Vulkan caveat, read in `wgpu-hal` 30.0.1 `vulkan/device.rs`:** `create_bind_group_layout`
  assigns Vulkan binding numbers from a running counter (`next_binding`), not the WebGPU binding
  number, and hands naga a `binding_map`. Passthrough SPIR-V must therefore be emitted with the
  remapped numbers. vkd3d-shader's explicit register → (set, binding) table does that at translate time.
- **DX12, read in `wgpu-hal` 30.0.1 `dx12/device.rs`:** a `DxilPassthrough` blob goes to the
  pipeline unchecked, and D3D12 itself accepts SM5 DXBC **(inferred)**. But wgpu's root signature
  puts all samplers in two shared ranges (registers 0–2047 / 2048–4095) behind a per-group sampler
  index buffer, and maps registers per group. Vanilla's `s0…`/`t0…`/`b0…` cannot line up without
  rewriting operands in the bytecode. Dead end unless Vulkan is unacceptable.
- Bevy: `PipelineCache` shaders go through naga. Passthrough modules need raw `wgpu` pipelines
  from `RenderDevice::wgpu_device()` in our own passes, which rsf-game's RRP passes are close to
  already. The alternative keeps Bevy's path: SPIR-V → naga `spv-in` (validated), if naga accepts the modules.
- Still ours to build either way: keyword → variant selection (exists in `rsf-shader-dump`);
  variant-specific parameters (`m_ParameterBlobIndices`, undecoded per FIDELITY.md § Offline
  shader bytecode: a blocker to close first); ISGN semantics → our vertex attributes; Unity cbuffer
  fill per draw/material/frame (the shader-oracle does this for G-buffer variants on D3D11);
  ShaderLab pass state → pipeline state; instancing/SRP-batcher variants; the Y flip naga normally
  injects for Vulkan **(inferred, check in the experiment)**.
- Names: Unity strips RDEF, but our cbuffer table knows `cb0[257].x` = `_DetailBlendFactor`.
  Inject `OpName`/`OpMemberName` into the SPIR-V before SPIRV-Cross/naga so drafts read with real
  property names. This is uTinyRipper's "DXShaderRestorer" idea applied one stage later (that
  tool's current state is **(unverified)**).
- Policy question for the user: a local cache of translated SPIR-V is derived from Facepunch's
  shaders. Keep it under the user's cache dir like other runtime-derived data, or translate every launch.

Recommendation: run path (b) first (drafts and a validator for existing WGSL ports: compile the
translated SPIR-V and our WGSL with the same inputs and compare outputs inside rsf-game, no D3D11
oracle process), and decide on (a) after the one-variant experiment.

## 4. Unity asset/runtime reimplementations

| Area | Candidate | Status / licence | Verdict |
|---|---|---|---|
| Asset reading | [AssetRipper](https://github.com/AssetRipper/AssetRipper) (GPL-3.0, 3.5 – 6000.4), [UnityPy](https://github.com/K0lb3/UnityPy) (MIT, 1.9.6, optional `TypeTreeGeneratorAPI` taking il2cpp + metadata), [UnityDataTools](https://github.com/Unity-Technologies/UnityDataTools) (Unity's own, build from source, .NET 9, "as-is") | Active | Not replacements for `rsf-assets`. Use UnityDataTools/UnityPy as **cross-checks** of a typed reader (dump the same object, diff fields). AssetRipper's value is exporting a subset into a Unity project for editor-side oracles |
| Engine C# | [UnityCsReference](https://github.com/Unity-Technologies/UnityCsReference) (master at 7000.0.0a23; reference-only licence: no modification or redistribution), package sources for uGUI / TMP / SRP Core (Unity Companion License; shipped inside every Editor install, mirrored at [needle-mirror](https://github.com/needle-mirror)) | Official | Read as specification, paraphrase like Facepunch code. The same assemblies ship managed with the server (§0), version-exact. Native parts (Animator, Shuriken, audio DSP) are in neither |
| Mecanim humanoid | Unity's [Mecanim humanoids](https://unity.com/blog/engine-platform/mecanim-humanoids) post (muscle referential = pre/post rotation + per-axis range and sign); [Overcore PR #96](https://github.com/Vraxo/Overcore/pull/96) (C#, 2026-11-30, "policy where Unity's internals are opaque", so not exact) | No verified exact open decoder found. AssetRipper/UnityPy/AssetStudio keep muscle curves as curves **(unverified this session)** | Port from the Avatar's `m_Human` data (already located: `research/client/skinning-probe.md` § Stage D) and verify against a live bone dump (#5). Fallback oracle: AssetRipper-export avatar + clips into Unity Editor 6000.3 and bake per-frame bone TRS (outputs stay in `out/`) |
| Blend trees / controller | none needed | — | Ours exists; 2D freeform trees (13 on the player controller) still to port from Unity's documented gradient-band formulas |
| Shuriken particles | [three.quarks](https://github.com/Alchemist0823/three.quarks) (MIT, TypeScript, "semi-compatible Unity (shuriken)" modules: colour/size/rotation over lifetime, force, orbital, texture sheet, sub-emitters, trails; a Unity converter is reported on the Babylon forum); YParticles3D (Godot, Unlicense, Shuriken-inspired CPU sim) | Community | No spec-exact reimplementation exists. Use three.quarks as a readable module-by-module model, serialized `ParticleSystem` objects as data, and the seeded live oracle (#5) as truth |
| uGUI layout | Unity's C# (above); `Facepunch.Flexbox` ([Facepunch/Facepunch.Flexbox](https://relatedrepos.com/gh/Facepunch/Facepunch.Flexbox) public repo, licence **(unverified)**; managed on the server) | — | Port RectTransform anchoring, CanvasScaler, LayoutGroup/ContentSizeFitter/LayoutRebuilder directly (a few thousand lines of readable C#). `taffy` (already in the lock via Bevy) can back Flexbox-driven panels; do not force uGUI layout groups into flexbox |
| TextMeshPro | `Unity.TextMeshPro.dll` managed on the server; font assets (atlas + glyph/kerning tables) and the `TextMeshPro/Distance Field` DXBC are in the bundles | — | Read prebaked SDF atlases with `rsf-assets`; shader via §3. Runtime-generated (dynamic) atlases need an SDF generator: [klyff_msdf](https://docs.rs/klyff_msdf) (pure Rust, 2026) is a candidate, exactness vs TMP's FreeType SDF unknown |
| Audio mixer / spatial | no reimplementation found | — | AudioMixer assets need our own snapshot/group interpreter; rolloff curves are serialized per AudioSource. See §5 for engines |

## 5. Rust / Bevy 0.20 ecosystem

| Need | Crate | Bevy 0.20 | Verdict |
|---|---|---|---|
| Particles | [bevy_hanabi](https://github.com/djeedai/bevy_hanabi) 0.20 (MIT/Apache; GPU compute sim; mesh particles, ribbons/trails; collision modifiers unchecked) | Yes (README table) | Expression-graph model does not map onto Shuriken curves/modules, GPU sim is not reproducible against a CPU oracle, and it renders through Bevy's passes, not RRP's. Use as a reference for instanced billboard plumbing only; write a deterministic CPU sim |
| Audio engine | [bevy_seedling](https://github.com/CorvusPrudens/bevy_seedling) 0.9 (Firewheel; `hrtf`, `effects`, `loudness` features; MIT/Apache) | Yes (README table) | Best fit: graph of custom nodes suits a ported AudioMixer and custom rolloff |
| | bevy_kira_audio / kira | **(unverified)** for 0.20 | Spatial support is volume + panning only (README) |
| | [audionimbus](https://lib.rs/crates/audionimbus) (Steam Audio 4.8.1; 0.14.0 2026-05-12), bevy_steam_audio 0.3.0-rc.1 | Tables stop at Bevy 0.18 | Only if occlusion/reverb fidelity matters later; which spatializer vanilla uses was not checked |
| UI | bevy_ui (taffy 0.14) vs egui vs own | bevy_ui 0.20 adds `FixedNode`, per-axis corner radii, `em/rem` ([notes](https://bevy.org/news/bevy-0-20/)) | Own retained tree mirroring RectTransform + our SDF text pass; bevy_ui's flex/grid model and text stack cannot reproduce uGUI pixel layout. egui stays for debug overlays |
| Text | glyphon (atlas text, not SDF), klyff (MSDF + cosmic-text) | — | Not needed for TMP prebaked atlases (§4) |
| Animation | bevy_animation | — | Already rejected (own interpreter); no change |
| Physics for prediction | — | — | Keep `rsf-physics` (PhysX-exact queries); nothing external matches vanilla |
| Image metrics | [NVIDIA FLIP](https://github.com/NVlabs/flip) v1.7 (BSD-3; C++ header `FLIP.h`, CLI, `pip install flip-evaluator`; LDR and HDR-FLIP, `.png`/`.exr`); Rust `nv-flip` 0.1.2 (bindings from 2023) | n/a | Add as a `fidelity` metric by calling the CLI/pip tool on existing shot pairs; HDR-FLIP suits `pre_post_hdr` EXR pairs |
| GPU debug | RenderDoc (in use), `wgpu` trace feature, Tracy (in use), [renderdog](https://github.com/Latias94/renderdog) (MIT/Apache; Rust in-app capture API + `qrenderdoc --python` helpers + MCP server exposing capture/export/find-event/replay to agents), [rdc-cli](https://pypi.org/project/rdc-cli/) (PyPI page did not load: **unverified**) | n/a | renderdog's in-app API lets rsf-game trigger its own `.rdc` at a scene hold; compare with what `fidelity rdc` already does before adopting |

## 6. Verification accelerators

| Tool | Use | Needs in-process access to the client? |
|---|---|---|
| [frida-il2cpp-bridge](https://github.com/vfsfitvnm/frida-il2cpp-bridge) (MIT; README: Unity 5.3.0 – 6000.3.x; works without `global-metadata.dat`; dump/trace/replace; Android/Linux tested, Windows "supported but may break") | Enumerate live objects by class, read fields, invoke unhashed Unity methods (`Animator.GetCurrentAnimatorStateInfo`, `RectTransform.GetWorldCorners`, `ParticleSystem.Simulate/GetParticles`, `Transform.localRotation`). Complements `tracer/getters.py`, which resolves icalls one by one | Yes: same frida session and the same refusal rules as `tools/il2cpp/tracer` |
| BepInEx 6 IL2CPP + UnityExplorer | Interactive scene/inspector UI in the client | Yes, and loads CoreCLR into the game; 6000.3 support **(unverified)**. Not recommended over frida |
| RenderDoc Python replay ([docs](https://renderdoc.org/docs/python_api/index.html); headless outputs supported) | Already used by `fidelity rdc` | Capture: yes (user-launched). Replay: no |
| apitrace | D3D11 call trace + retrace of a vanilla frame sequence (deterministic re-render of the same calls) | Capture: yes. From prior knowledge, **(unverified)** on Unity 6 |
| PIX | D3D12 only; vanilla renders with D3D11 here, so not applicable **(prior knowledge)** | — |
| UnityDataTools / UnityPy | Offline second reader for asset fields (§4) | No |
| Unity Editor 6000.3 + AssetRipper export | Editor-side oracle for humanoid baking and particle simulation when a live session is impractical | No (offline, user's own install; outputs under `out/`) |
| NVIDIA FLIP | Perceptual diff maps (§5) | No |

Seeded particle oracle detail: Unity documents `ParticleSystem.useAutoRandomSeed`, `randomSeed`
and `Simulate(t, withChildren, restart, fixedTimeStep)`; with the seed fixed, `GetParticles`
returns position/velocity/size/colour/lifetime arrays to diff against our CPU sim. Run-to-run
reproducibility on this build is the thing experiment #5 must establish.

## 7. Prior art

- [banteg/crimson](https://www.mintlify.com/banteg/crimson/reverse-engineering/runtime/differential-testing)
  (Crimsonland rewrite): Frida capture of the original → headless replay of the same inputs →
  tick-by-tick state checkpoints with field-level divergence reports; fixed seeds; original bugs
  kept behind a flag so parity tests still pass. Same shape as our server `replay`; the lesson for
  the client is to checkpoint **state** (animator, particles, UI rects), not only pixels.
- Engine reimplementations that require the user's game data: [OpenTS2](https://github.com/LazyDuchess/OpenTS2),
  [unity-arcanum](https://github.com/Suvitruf/unity-arcanum), [SanAndreasUnity](https://github.com/in0finite/SanAndreasUnity),
  [nd-unity-client](https://github.com/blackwind2026/nd-unity-client) (AGPL). All re-host old
  non-Unity games inside Unity. None reimplements a Unity IL2CPP client outside Unity; no reusable code.
- Rust-specific: [RustWorldJS](https://github.com/Dezinater/RustWorldJS) (`.map` read/write),
  Adsito's RustMapEditor and Dezinater's fork (prefab loading from bundles inside the Unity
  Editor), Facepunch's Rust.World SDK, RustEdit (closed). No open renderer of Rust's bundles
  outside Unity was found besides `rustmap-assets`, which `rsf-assets` already forks.
- Unleashed Recompiled / XenosRecomp: shipped a full game on translated shaders with a hash-keyed
  cache; supports the bet in §3 that translation beats hand-porting at scale.

## 8. Dead ends

- Perfare Il2CppDumper (no v39), DX12 raw-DXBC passthrough (sampler heap + register mapping),
  dxbc-spirv as a first choice (SPIR-V 1.6 only, no stable embedding API), AssetRipper premium
  IL2CPP decompilation (10–20%), LLM4Decompile (C on Linux), bevy_hanabi as the Shuriken runtime,
  bevy_ui/egui as the uGUI runtime, PIX (D3D12), the 2019 Mono client, any tool that promises
  compilable C# for hashed Facepunch assemblies.
- Generic muscle-clip converters: none verified to decode Unity muscle space exactly outside Unity.

## 9. Not verified this session

- Years on Cpp2IL/DXVK release dates (pages show day and month only); BepInEx/Il2CppInterop on
  metadata v39; bevy_kira_audio on Bevy 0.20; 3Dmigoto decompiler licence and quality; HLSLcc
  without RDEF; current Tint SPIR-V version limits; `rdc-cli`; whether server-side `Rust.UI.dll`
  method bodies are complete (experiment #2 answers it); D3D12 accepting unsigned/stripped Unity DXBC.
- The vkd3d interface description comes from header documentation surfaced by search (the WineHQ
  GitLab blocked direct fetches); confirm field names against the 2.2 `vkd3d_shader.h`.
