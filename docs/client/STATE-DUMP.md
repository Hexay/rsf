# Graphics state dump: vanilla vs ours, by value

This compares values directly, not screenshots. We read the values vanilla's client actually holds
and sends, at two layers, and diff them by name against the values our client sends.

- **Layer A, object state** (`tools/il2cpp/tracer`, Frida): every live Material, shader global,
  global keyword, compute parameter, Light, RenderSettings field and graphics-singleton C# field.
- **Layer B, GPU uploads** (`tools/il2cpp/gputap`, Frida D3D11 hook): for one armed frame, every
  draw/dispatch with its shader bytecode hash and the bytes of every bound constant buffer. These
  are decoded to property names with shader-oracle's per-variant layouts.
- **Ours** (`rsf-game --dump-state`): layer A's schema, written from our ECS/render state.
- **Diff** (`fidelity statediff`): compares any two state files by name.

## Session (the iteration loop)

1. `tools/fidelity/state-session.sh [label]`, from your own terminal (Claude Code reaps its
   background shells under memory pressure unless `CLAUDE_CODE_DISABLE_BG_SHELL_PRESSURE_REAP=1`).
   It starts the server with the director on `data/fidelity/state.toml` and gputap. Then you start
   RustClient.exe directly and connect once. The tracer attaches when the player wakes.
2. Each vanilla pass: `tools/fidelity/state-vanilla.sh` (~48 s, no restart, no reconnect). The
   director re-runs on `<signal_file>.rerun` and reloads the scene file, so scene edits apply.
3. Each change on our side: `tools/fidelity/state-build.sh rsf-game` (~10 s for a one-file
   edit), then `tools/fidelity/state-run.sh <build> <label> data/fidelity/state.toml` (render
   with a 2 s settle (`SETTLE_MS`) + all statediffs in parallel; `NO_RENDER=1` re-diffs only).

Requirements:
- gputap must attach before the client creates its shaders, or no draw is named.
- Exactly one RustClient.exe may run; the attach guard refuses otherwise.

`tools/fidelity/state-selftest.sh` checks the director re-run with rsf-game standing in for the
client.

## Schema `state.json` (shared by every producer)

```jsonc
{
  "schema": 1,
  "source": "vanilla-objects" | "vanilla-gpu" | "rsf",
  "build": "26140533",
  "scene": "beach_noon",          // director scene, or "manual-N"
  "t_ms": 123456,                 // since attach / process start
  "globals":   { "<name>": { "type": "float|int|vector|matrix|texture", "value": <v>, "by": "<setter method or null>" } },
  "keywords":  ["<global keyword enabled>", ...],
  "materials": [ { "name": "<Material.name>", "shader": "<Shader.name>", "keywords": [...],
                   "queue": 2000, "instance": false,
                   "props": { "<name>": { "type": "...", "value": <v> } } } ],
  "blocks":    [ { "renderer": "<GameObject path>", "material": "<name>", "props": { ... } } ],
  "compute":   { "<ComputeShader.name>": { "<name>": { "type": "...", "value": <v>, "by": "..." } } },
  "lights":    [ { "name": "...", "type": "Directional", "color": [r,g,b,a], "intensity": 1.0,
                   "rotation": [x,y,z,w] } ],
  "render_settings": { "<field>": <v> },
  "objects":   { "<C# type>": { "<field>": <v> } },
  "draws":     [ { "seq": 0, "kind": "draw|dispatch", "shader": "<Shader.name or null>",
                   "pass": "...", "keywords": [...], "stage": "vs|ps|cs|ds|hs",
                   "dxbc_hash": "<fnv64 hex>", "cbuffers": { "<name>": <v> } } ]
}
```

Value encoding:
- float → number; int → integer; vector/color → `[x,y,z,w]`; matrix → 16 numbers, column-major as
  Unity stores them.
- texture → `{ "name", "width", "height", "format", "dim" }`, or `null`. Never a raw pointer.
- `draws` is only set by layer B. Any field a producer can't fill is omitted, not nulled.
- Output path: `out/state/<build>/<label>/<source>/<scene>.json`.

## Layer A usage

```
task il2cpp:state:check -- [--build B] [--unity-player <install>/UnityPlayer.dll]   # offline
task il2cpp:state -- --label <label> [--dump-every S] [--signals F]   # background, then start RustClient.exe directly
```

- Same attach rules as `il2cpp:trace` (tools/il2cpp/README.md § Runtime tracer): it attaches
  only to a RustClient.exe you started directly and never launches it. It writes one dump per
  director `capture` line in `out/fidelity/signal.jsonl` (`--signals` to change), one every
  `--dump-every` seconds (`manual-N`), and the usual trace under `out/il2cpp/<build>/runtime/<label>/`.
- Output: `vanilla-objects/<scene>.json`, plus `<scene>.meta.json` with the work time, frames
  spanned, the largest task, read errors and getters that didn't resolve.
- How values are read. Everything below is read through Unity's own getter icalls, called on
  the main thread from inside a hooked `Shader.SetGlobal*`:
  - `globals`: every name a `SetGlobal*` or `CommandBuffer.SetGlobal*` set, in this session or
    an earlier trace, read back with `Shader.GetGlobal*`. `by` is the calling method.
  - `keywords`: every enabled global keyword (`GlobalKeyword` count, `IsKeywordEnabledFast`).
  - `materials`: every loaded Material (`Resources.FindObjectsOfTypeAll`). Its props are its
    shader's declared properties. Matrices and undeclared names come from the setter trace and
    carry `by`.
  - `lights`: active-scene lights. `render_settings`: `RenderSettings` getters.
  - `objects`: `Camera` (main), `QualitySettings` and `Screen` come from getters. The C# types
    in `tools/il2cpp/tracer/state_config.py` (one row per type) are read by IL2CPP reflection
    to depth 2. Enums are ints, Unity objects are `{ "$ref", "name" }`, an array over 64 is
    `{ "$len" }`, and a type with no instance is `{ "$missing" }`.
- From the setter trace only:
  - `compute`: Unity has no ComputeShader getters, so a parameter set before attach is missing.
  - `blocks`: not written.
- Optional additions to the schema:
  - lights carry `position`, `shadows`, `shadowStrength`, `bounceIntensity`, `range` and
    `cullingMask`;
  - texture `format` is the GraphicsFormat name and `dim` is the TextureDimension name.
- Frame cost: by default a dump runs in one go on the main thread (one hitch of its work time,
  ~3.5 s in run3 before the speedups in research/16-iteration-speed.md), so its values are one
  frame's. `--dump-budget-ms N` spreads it over frames instead: small tasks (4 materials, 64
  globals or 512 keywords each) at most N ms per 16 ms window (run3 used 4: ~10 s of wall per
  dump). `--runtime v8` runs the agent on V8 instead of QuickJS. The live cost is in the meta file.

## Layer B usage

```
task il2cpp:gputap -- --label <label> --signals out/fidelity/signal.jsonl --decode   # background, then start RustClient.exe directly
task il2cpp:gputap -- --label <label> --arm                                          # one frame per Enter (manual-N)
shader-oracle gputap out/state/<build>/<label>/gputap-raw/<scene>[,...] [--build B] [--out f|dir]
```

- Same attach rules as Layer A. Start it before the client: a shader created before attach can't
  be identified (`"shader": null`, `"unknown"`). Hooks, cost and limits: tools/il2cpp/gputap/README.md.
- Raw capture: `gputap-raw/<scene>/`; decoded: `vanilla-gpu/<scene>.json`. `--decode` decodes
  in the background after each `done`. Program identification is cached per install build in
  `out/state/<build>/gputap-ident.json` (delete it to rescan).
- `draws`: one entry per bound stage of each draw/dispatch, in call order (`seq`). `cbuffers` are
  named by the identified variant's layout. Int fields are integers. Arrays are lists, cut at 64
  elements. Vectors have their declared width (a float3 has 3 numbers).
- `globals`: every value from a non-compute draw whose name is not one of the shader's declared
  properties. Values in `UnityPerMaterial`/`UnityPerDraw*`/`UnityInstancing*` buffers and
  per-object `unity_*` builtins are excluded. A texture bound under an undeclared name is a global
  texture. Last write in the frame wins.
- `compute`: per ComputeShader, every kernel constant, last write wins.
- Optional additions to the schema:
  - a global or compute value whose draws disagree has `conflicts: [{ value, draws }]`;
  - stage entries carry `srvs` (texture name to texture value) and `unknown`;
  - the draw's first stage entry carries `call`, `args`, `targets`, `depth_target` and `state`
    (`blend`/`depth`/`raster` as fnv64 of the D3D11 desc, `blend_factor`, `sample_mask`,
    `stencil_ref`);
  - texture `format` is the DXGI format name, and `dim` is the view dimension (`2D`, `Cube`, ...);
  - a top-level `gputap` object holds the capture stats and identified/unidentified counts.
- No `by`, `keywords`, `materials`, `lights`, `render_settings` or `objects`: GPU uploads don't
  carry them.

## Ours

```
rsf-game --map <file.map> --fidelity data/fidelity/tier1.toml --shot-dir out/fidelity/<run> \
  --dump-state out/state/<build>/<label> [--dump-passes] [--scenes a,b]
```

Works live (`--connect`) too; `tools/fidelity/rdc/vanilla-session.sh --dump-state` passes it to
our render step (`out/state/<build>/<run name>`). It writes `<dir>/rsf/<scene>.json` when the frame
is grabbed, from what we upload that frame.

- Every vanilla name, section and Unity type comes from one module,
  `crates/rsf-game/src/fidelity_mode/statedump/names/`. Values with no vanilla name are written
  as `rsf:<name>`, so the diff lists them as ours-only.
- `globals`: sky/TOD, fog, light, ambient and grading (`passdump::inputs`); the cloud values
  VolumeClouds sets globally; the ocean look; RRP lanes (`rsf:rrp_*`).
- `compute`: cloud kernel parameters, keyed by vanilla's ComputeShader names (`CloudMarch`,
  `CloudWeatherGen` incl. the weather lerp, `CloudShadowMarch`).
  The previous/cirrus weather maps are under `rsf:<prefix>`.
- `materials`: every material a visible draw renders, with its install name, shader, serialized
  keywords and queue. Props are under the Unity names the family mapping read them from. Colours
  we convert carry `"space": "linear"`. Foliage `_BaseColor` is the multiplier the shader uses.
  Textures give only size, format and dimension.
- `lights` (`rsf:Sun`, Directional), `render_settings` (ambient, reflection), `objects`
  (`TOD_Sky`, `Climate.WeatherStateBlend`, `QualitySettings`, `Camera`).
- Not written yet: global `keywords` (always empty), terrain, grass, the ocean material's own
  props, sky dome and cloud composite materials, `blocks`, `draws`.
- Optional schema additions: `Entry.space`; texture fields other than width and height are
  optional; extra light fields (`shadowStrength`, `rsf:illuminance`).

## Diff

```
fidelity statediff <a.json> <b.json> [--allow data/fidelity/state-allow.toml]
                   [--tol rel=1e-3,abs=1e-5] [--out <dir>]      # task fidelity:statediff -- a b
```

- Default output is `out/state/<build>/<label>/diff/<scene>/report.{md,json}`. Exit codes:
  0 = clean or everything allow-listed, 1 = open findings, 2 = bad input.
- Matching:
  - globals and `render_settings` by name;
  - materials by (name without ` (Instance)`, shader), then props by name;
  - compute by (shader, name). A name left over on both sides pairs with the closest value under
    any shader key.
  - objects by (type, field);
  - lights by name, then by type;
  - draws, when either side has them, in sequence order by shader + pass + sorted keywords, then
    their cbuffers by name.
- Keys look like `globals.<n>`, `materials.<name>|<shader>.props.<p>`, `compute.<s>.<n>`,
  `objects.<type>.<field>` and `lights.<a>~<b>.<field>`.
- What it reports:
  - value mismatches, sorted by relative error, with both values and `by`;
  - names only one side has;
  - keyword set differences, globally and per material;
  - type changes (int and float count as the same type).
- Hints attached to findings:
  - `colour space?`: the rgb values match after gamma-to-linear.
  - `permuted/negated?`: xyz is a permutation and/or negation of the other side's.
  - `scale factor? xR`: every component has the same ratio R. This hint is also given when two
    or more values share a ratio within one group: a material, one prop across all materials,
    or a section.
- Allow-list entries in `data/fidelity/state-allow.toml` are `key` globs (`*`), with optional
  `kind` (`value|type|only_a|only_b|keywords`) and `scene`. Each needs a one-line `reason`.
