# tools/il2cpp — client IL2CPP decompiler

Ghidra C for the Rust client's `GameAssembly.dll`, so client-side formulas (shader globals, TOD,
water, clouds, terrain) are read rather than assumed. Outputs live under `out/il2cpp/<build>/`
(never tracked: Facepunch's code).

## Setup (once per client build)

Inputs: `out/il2cpp/<build>/{GameAssembly.dll, global-metadata.dat}` from the client install, and
`out/il2cpp/<build>/inspector/*.tsv` (Il2CppInspector method/metadata tables).
Tools in `out/tools/`: Ghidra 12.2 (`ghidra/`, PyGhidra venv `ghidra/venv` with pefile + numpy),
Temurin JDK 25 (`jdk25/`; Ghidra 12 rejects JDK 21), .NET 10 (`dotnet10/`), Il2CppInspectorRedux
legacy CLI (`il2cppinspector/legacy/`).

`task il2cpp:setup -- <build>` runs `inspect, import, extents, labels, types` (about 10 min):

- No whole-program auto-analysis: it takes 4+ hours on this 250 MB binary. A function is
  disassembled within its `.pdata` range and created the first time it is decompiled, along
  with its direct callees.
- Labels: methods `Type::Method` (obfuscated `%<sha>` names cut to 8 hex), `TI_` TypeInfo,
  `MI_` MethodInfo, `SL_` string literals (Assembly-CSharp literals are encrypted).
- Types: `il2cpp-types.h` (~640k types) gives `this->fields.X` names.
- Signatures: the inspector's C signature is applied only when it has `this`. On this build
  many instance methods are listed without it, so set one by hand with `sig`.

## Queries

`task il2cpp:serve` (background; holds the project open, so parallel callers share one JVM),
then `task il2cpp -- <op> ...`, or `py -3 tools/il2cpp/decomp.py <op> ...` (any python):

| op | arg | result |
|---|---|---|
| `find` | `Type::Prefix`, substring, or `0x` VA | matching methods |
| `decomp` | same (`--limit N`, `--out file`) | Ghidra C per match |
| `refs` | `0x` VA | every code site referencing it: calls plus RIP-relative slot loads (raw scan, ~4 s) |
| `sym` | regex | labels |
| `sig` | `"0xVA <C signature>"` | applies it (e.g. adds `VolumeClouds * this`) |

String literals: `py -3 tools/il2cpp/declit.py <decomp.c>...` decrypts every literal a decompile
passes to the decrypt helpers (shader property names, convar names); `.cctor`s that fill
`Shader.PropertyToID` statics are the usual place to decode.

## Runtime tracer (`tracer/`)

`task il2cpp:trace -- [--label L] [--every S] [--seconds N] [--series _A,_B]`, then start
`RustClient.exe` directly (Facepunch's EAC-disabled launch, as for RenderDoc) and join our
server. It refuses while Rust.exe (the EAC launcher), EasyAntiCheat or start_protected_game runs,
or if the client loaded an anti-cheat module, and never launches the client itself.

- `targets.py` resolves each Unity setter's icall slot (31: Shader/CommandBuffer globals,
  compute and material params, keywords, Light, RenderSettings, PropertyToID). `agent.js`
  (Frida) hooks the native function a slot points to once Unity fills it, so inlined call sites
  are caught; ids get names from PropertyToID. A slot's first call is missed (it fills the slot).
- Output `out/il2cpp/<build>/runtime/<label>/`: `latest.json` / `latest.tsv` (per setter, object
  and property: last value, call count, up to 4 calling methods, one backtrace), `snapshot-N.json`,
  `series` for `--series` names (every change, ms since attach).
- Attached after the client registered its properties (e.g. at the main menu), ids lack names:
  the agent looks up every name earlier traces saw with the original PropertyToID on the main
  thread (inside a hooked setter).
- `scenes.py <runtime dir> <signal.jsonl> <server.log>` writes `scene-<name>.json`, the snapshot
  taken during each director scene's hold.
- `compare.py <latest.json> <rsf-game passes/<scene>/inputs.json>` diffs vanilla's globals
  against ours by name.
- Venv: `out/tools/frida/venv` (frida, capstone, pefile).

Icall pointer slots (`Shader.SetGlobalVectorImpl_Injected` 0x1917091E8, `Mathf.GammaToLinearSpace`
0x19170A3C0 on 26140533; found via `UnityEngine.X::Y` strings) are the way in: `refs <slot>` lists
every caller of a Unity API. Heap: `IL2CPP_GHIDRA_HEAP` (default 5g; the JVM fails at start when
commit is short).
