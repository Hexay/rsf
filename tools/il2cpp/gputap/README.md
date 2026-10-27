# gputap: one frame of vanilla D3D11 uploads

Layer B of the graphics state dump (`docs/client/STATE-DUMP.md`). A Frida agent attached to a
`RustClient.exe` the user started directly records, for one armed frame, every
draw/dispatch: the bound VS/HS/DS/GS/PS/CS (by bytecode), the bytes of every bound constant
buffer, SRVs (debug name, size, format, dimension), render targets, blend/depth/raster state and
the call's arguments. `shader-oracle gputap` names it all through the install's per-variant
layouts.

Same rules as the tracer (`guard.py`): refuses while Rust.exe / EasyAntiCheat /
start_protected_game runs or when the client has an anti-cheat module loaded, never launches the
client. It can run alongside `il2cpp:trace`/`il2cpp:state` (separate Frida sessions).

## Use

```sh
task il2cpp:gputap -- --label run1 --signals out/fidelity/signal.jsonl --decode   # background it
task il2cpp:gputap -- --label poke --arm      # one frame per Enter: manual-1, manual-2, ...
```

Start it first, then start the client directly (the EAC-disabled launch): attaching before the
client creates its D3D device is what makes every shader identifiable (below). Each director
`capture` line arms the next frame; the run ends after the director's `done`.
Options: `--build` (default 26140533), `--seconds`, `--log-mb` (armed-frame log, default 256),
`--arena-mb` (constant-buffer shadows, 64), `--oracle <shader-oracle.exe>`
(default `target-oracle/release/shader-oracle.exe`, `sh tools/shader-oracle/build.sh build`).

Output under `out/state/<build>/<label>/`: raw captures in `gputap-raw/<scene>/`, decoded state in
`vanilla-gpu/<scene>.json` (`--decode`, or later
`shader-oracle gputap gputap-raw/<a>,gputap-raw/<b> [--build B] [--out file|dir]`).

## How it hooks

- **Device and context.** At attach the agent creates a throwaway device and swap chain on a
  hidden STATIC window; their vtables give the addresses of the d3d11/dxgi functions every device
  shares, and it hooks those functions (not vtable slots), then releases the throwaway objects.
  `D3D11CreateDevice(AndSwapChain)` are hooked too: a device the client creates later has its own
  vtable addresses adopted at once. At the first `Present` the swap chain's device gives the
  immediate context; only that context is recorded and it re-adopts that device's vtables (covers
  a device whose functions differ from the throwaway one, e.g. other creation flags).
- **Shaders created before attach.** D3D11 has no way to read bytecode back from a shader
  object, so `Create*Shader` must be seen. Started before the client, gputap sees all of them.
  Attached late, draws using an unseen shader get `"shader": null,
  "unknown": "shader created before attach"`; frame.json's `stats.unknown_shader_objects` counts
  them. Shader keys are the DXBC container checksum + length (no hashing in-process).
- **Constant buffers.** Always on: `CreateBuffer` (initial data), `Map`/`Unmap` with WRITE,
  WRITE_DISCARD or WRITE_NO_OVERWRITE (buffers over 64 KiB with NO_OVERWRITE only while armed)
  and `UpdateSubresource(1)` keep a shadow copy and version per constant buffer. A buffer never
  written since attach is read back through a staging copy at the end of the armed frame.
- **Arming.** `arm(scene)` takes effect at the next `Present`; the frame ends at the one after,
  where the agent describes every kept object and sends the log. Binding state is read per draw
  through the context's own getters (`*GetShader`, `*GetConstantBuffers1`, `*GetShaderResources`
  (slots 0-63), `OMGet*`, `RSGetState`), so no binding call needs hooking.
- **Cost.** The per-call hooks are a CModule (`hot.c`): disarmed, Draw*/Dispatch* return at once
  and Map/Unmap/UpdateSubresource add a type check plus a memcpy for constant buffers; only
  Present, shader creation and ExecuteCommandList run JS. Armed, each draw costs ~25 getter calls
  in C (estimated a few µs, so ~10k draws ≈ tens of ms of hitch on that frame). JS per call
  would have cost a JS transition on every Map of every frame.

Not recorded: deferred contexts (`stats.deferred_lists` counts ExecuteCommandList calls in the
armed frame), indirect-draw arguments (GPU side; the args offset only), UAVs, samplers, vertex
input. CopyResource into a constant buffer is not shadowed.

## Raw capture

`gputap-raw/<scene>/frame.json`: `{gputap: 1, build, scene, t_ms, stats, draws: [{seq, call,
kind, args, stages: {vs|ps|...: {shader: <key>|null, object, cbuffers: [{slot, blob, first, num,
size}], srvs: [{slot, texture}]}}, targets, depth_target, state: {blend, depth, raster (fnv64 of
the GetDesc bytes), blend_factor, sample_mask, stencil_ref}}]}`; `shaders/<key>.dxbc`; `cb/<hash>.bin`
(the bytes the shader sees from its first constant on). `gputap-raw/_shaders/` caches every
bytecode the session saw.

### Raw log

The agent's binary log (parsed by `rawlog.py`), little-endian: per draw `u32 tag=1, seq, kind,
args[5]`, a 176-byte block (`u64` shader per stage vs hs ds gs ps cs, 8 RTVs, DSV, blend, depth,
raster; `f32` blend factor[4]; `u32` sample mask, stencil ref; pad), then records until
`u32 0xE0`: `0xC0|stage, slot, u64 buffer, version, first, num, pad` (constant buffer),
`0x50|stage, slot, u64 view` (SRV), `2, len, u64 buffer, version, offset, bytes` (contents, once
per buffer version per frame; ranged bindings carry their range). Version `~0` = read back.
A draw cut short by a full log keeps tag 0 and ends the log (`stats.log_full`).

## Decoder check

`fromrdc.py <rdc export>/<scene> <raw dir>` rewrites a `fidelity rdc export` scene as a raw
capture. On `out/fidelity/vanilla-20261025-1414` (5 scenes, 607 draws) `shader-oracle gputap`
named the same shader for all 592 draws `shader-oracle runtime` identified, and all 36,325
comparable named values were equal (3,040 of them int fields that runtime prints as float bits;
128 int fields whose bits are NaN as floats runtime cannot show).
