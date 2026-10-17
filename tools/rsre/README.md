# rsre — Rust-server reverse-engineering index

Per-build method index + decompiled source of the dedicated server's managed assemblies, and a
differ between builds. Step 1 of `research/11-parity-tooling.md`. Output goes to `out/decomp/<build>/`
(gitignored: it is Facepunch's code and must never be committed).

```
rsre snapshot <server-or-archive-dir> [--build <id>] [--no-source] [--ilspycmd <path>]
rsre diff <old-build> <new-build> [--type <prefix>] [--generated] [--list]
rsre show <build> <key-substring> [--il]
```

- `snapshot` writes `index.json` (Cecil, ~3 s for ~60k methods) and, unless `--no-source`, a full
  `ilspycmd -p` project per assembly under `src/<assembly>/` (minutes). The assembly list is
  `assemblies.json`. Existing `src/<assembly>` dirs are skipped.
- `diff` groups added / removed / changed methods by type, most-affected first.
- `show` decompiles matching methods from that build's own DLLs; `--il` prints the canonical text
  the hash is taken over instead.

Build id: read from `<library>/steamapps/appmanifest_258550.acf` first — a steamcmd install can hold
a stale manifest copy inside its own `steamapps/` — then the install's own manifest, then an
archive's `BUILD.txt`.

## Method keys

`Namespace.Type/Nested::Name`arity(ParamType,…)`, with compiler-generated ordinals wildcarded.
Stable across builds for a method whose name and parameter types are unchanged. Keys that collide
after wildcarding (generated members only) get `~2`, `~3` in metadata order.

## Hashing

SHA-256 (first 16 bytes) over a canonical text of the method (`IlHasher.Canonical`):

- return type, local types, every instruction as `opcode operand`, exception handlers;
- metadata tokens replaced by resolved full names; branch targets by instruction index; floats by bits;
- compiler-generated ordinals (`<>c__DisplayClass12_0`, `<Spawn>b__3_0`, `<Run>d__5`, `<M>g__L|5_0`)
  wildcarded to `#`, because adding an unrelated lambda renumbers them;
- lambdas, local functions and async/iterator `MoveNext` bodies are **folded into their owner**, so a
  changed lambda shows up as a changed method. Generated methods are hidden from `diff` by default
  (`--generated` shows them).

Equal hash ⇒ same IL. A different hash can still be invisible in decompiled C#: when a callee gains
an optional parameter, callers start passing the default explicitly and the decompiler elides it.
Use `show --il` to see the real difference.
