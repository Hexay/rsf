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

Icall pointer slots (`Shader.SetGlobalVectorImpl_Injected` 0x1917091E8, `Mathf.GammaToLinearSpace`
0x19170A3C0 on 26140533; found via `UnityEngine.X::Y` strings) are the way in: `refs <slot>` lists
every caller of a Unity API. Heap: `IL2CPP_GHIDRA_HEAP` (default 5g; the JVM fails at start when
commit is short).
