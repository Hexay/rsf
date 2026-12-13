# rsf-shader-xlate

Runs the client's own compiled D3D11 shaders on wgpu: finds a shader pass and keyword variant in
the player's install, translates its DXBC at load, and hands back modules plus a reflected
interface. Nothing translated is ever shipped or written into the repository.

```
install (rsf-assets) --find--> DXBC + Unity layout
  --vkd3d-shader--> SPIR-V --spirv::legalize--> passthrough module (Vulkan)
                           --nan::hoist + naga--> WGSL (any backend) or the reason it failed
```

`Translator::pass(&find::pass_blobs(..)?)` gives a `Pass`: both stages, each with `wgsl:
Result<String, String>`, `spirv`, and `resources` (constant buffers, textures, samplers).
Constant-buffer field names and offsets come from the Unity layout (`Pass::vs_layout`,
`ps_layout`); `fill::globals` builds a buffer's bytes from values by name. With the `wgpu`
feature, `gpu::PassPipeline` builds and draws a fullscreen pass, or with `with_raster` a mesh
pass: `gpu::VertexFeed` places each VS input by semantic (`Stage::semantics`) in the caller's
vertex buffer, streams the mesh lacks read a constant buffer (zero; white for COLOR), and
`bind_groups_with` binds constant buffers the caller keeps across draws. `material::Constants`
answers a material's constants by Unity name (property, `_ST`, `_TexelSize`, `_HDR`).

`rsf-xlate <shader> [<pass name|index> [KEYWORD,..]]` lists a shader's passes or translates one
and prints its interface.

## vkd3d

DXBC to SPIR-V is vkd3d-shader (LGPL 2.1+). It is loaded at run time as a DLL through its C API
and never linked statically or redistributed with this repository. Version 1.19 or newer.

Looked for, in order: `RSF_VKD3D` (the DLL or its directory), `<cache root>/vkd3d/`
(`%LOCALAPPDATA%/rsf/vkd3d/` on Windows), beside the executable, the system loader's path.
The file is `libvkd3d-shader-1.dll` (`libvkd3d-shader.so.1` on Linux); the MinGW build also
needs `libgcc_s_seh-1.dll` next to it.

Getting it on Windows: there is no official binary and MSYS2 has no package. Fedora builds one:
download the `mingw64-vkd3d` RPM (1.19+) and the `mingw64-gcc` runtime RPM that carries
`libgcc_s_seh-1.dll` from a Fedora mirror, unpack both with `bsdtar -xf <rpm>`, and copy the two
DLLs from `usr/x86_64-w64-mingw32/sys-root/mingw/bin/` into `%LOCALAPPDATA%/rsf/vkd3d/`. On
Linux install the distribution's vkd3d package.

Without it, translation fails with an error naming this section; shaders already in the cache
still load.

## Fix-ups

vkd3d's output is valid Vulkan SPIR-V but uses things wgpu or naga do not take. On the words:

- `spirv::legalize` (both routes): `SPV_KHR_shader_draw_parameters` dropped, base vertex becomes
  a zero private variable (draw with base vertex 0); texel buffers become 1D textures.
- `spirv::rebind` (passthrough): descriptor set = the stage's group, binding = rank.
- `nan::hoist` (naga route): NaN float constants (Unity's FXAA carries one) become a private
  `u32` bit-cast at function entry; naga rejects NaN literals.
- `spirv::demote_point_size` (naga route): the PointSize built-in becomes a plain output.
- `mirror::negate_z` (both routes, `Translator::mesh_pass` only): every read of the vertex
  inputs POSITION, NORMAL and TANGENT is negated in z, so a caller whose meshes are Unity's
  mirrored along z feeds them as stored and the stage computes on Unity's mesh. Its WGSL is
  cached beside the plain one (`g0m.wgsl`).

## Bindings

Vertex resources sit in bind group 0, fragment resources in group 1. WGSL binding numbers:
constant buffer `cbN` = N, texture `tN` = 100 + N, sampler `sN` = 300 + N. SPIR-V passthrough
uses the resource's rank in `Stage::resources` instead, because wgpu-hal numbers Vulkan bindings
by position in the layout.

## Backends

- Vulkan: WGSL, or SPIR-V passthrough when naga produced no WGSL (`Features::PASSTHROUGH_SHADERS`).
- DX12 with DXC (`dxcompiler.dll`): WGSL only.
- DX12 with FXC: refused (`gpu::Caps::check`). FXC drops integer bit patterns that DXBC keeps in
  float registers; results are wrong, silently.
- Anything else: refused as unverified.

## Cache

`RSF_SHADER_CACHE`, else `%LOCALAPPDATA%/rsf/shader-cache/` (`$XDG_CACHE_HOME/rsf/...`,
`~/.cache/rsf/...`). Keyed by a hash of the DXBC and this crate's translation version
(`cache::SALT`; bump it when a fix-up changes): `<key>.spv`, `<key>.g<group>.wgsl`, or
`<key>.g<group>.wgsl-err` with naga's reason. The cache holds Facepunch's shaders in another
form: it stays on the user's machine.

## Tests

Unit tests need nothing. `tests/install.rs` translates real passes and skips, saying why, without
a client install or vkd3d. Execution is checked against D3D11 by `shader-oracle xlate-post`
(docs/client/POST.md).
