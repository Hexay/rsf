# rsre — Rust-server reverse-engineering index

Per-build method index + decompiled source of the dedicated server's managed assemblies, and a
differ between builds. Output goes to `out/decomp/<build>/`
(gitignored: it is Facepunch's code and must never be committed).

```
rsre snapshot <server-or-archive-dir> [--build <id>] [--no-source] [--ilspycmd <path>]
rsre diff <old-build> <new-build> [--type <prefix>] [--generated] [--list]
rsre show <build> <key-substring> [--il]
rsre xref <build> <query> [arg] [--json]
rsre ledger <build> [--since <old-build>] [--repo <path>] [--types] [--report <path>]
rsre surface <build> [--check] [--repo <path>]
rsre packet <build> <system|Type.Method|all> [--systems data/systems.toml] [--repo <path>]
rsre census <build> <census.json> [--systems data/systems.toml] [--repo <path>]
rsre queue <build> [<system|Type.Method>] [--ready] [--top <n>] [--census <json>]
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

## New build

Codecs and bakes are build-pinned: capture on the build they target. Install first (docs/truth/LINUX-INSTALL.md), then:

1. `rsre snapshot`; `task ledger -- <new> --since <old>` and re-check every port it lists.
2. `task proto:schema proto:gen proto:sav proto:gate`.
3. `task truth`, `task tap capcheck` (`task tap` and `proto:sav` are pwsh: Windows only, not runnable on the Linux devbox).
4. `task physics:bake building:bake`.
5. Confirm the network protocol (`Rust.Protocol.network`, `rsf_net::PROTOCOL`).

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

## xref

Cecil queries over the build's own DLLs (`index.json`'s `ManagedDir`). A sample of indexed hashes is
re-checked first: a live install that has updated since the snapshot is refused, not misreported.

| query | arg | rows |
|---|---|---|
| `callers` / `callees` | `Type::Method` or `Type::Method(P1,P2)`; `Type::*` = every member | call, callvirt, newobj, ldftn sites |
| `reads` / `writes` | `Type::field`; `Type::*` = every field | ldfld/stfld (static too); `ldflda` counts as both |
| `subclasses` | `Type` | transitive subclasses and interface implementers, with depth |
| `strings` | .NET regex | every `ldstr` literal matching, with its method |
| `convars` | — | members with a `ConsoleVar`-derived attribute (`ServerVar`, `ClientVar`, `ServerUserVar`, `ServerAllVar`, `ReplicatedVar`, `RconVar`) |
| `rpcs` | — | methods with `[BaseEntity.RPC_Server]`: the client→server RPC surface |
| `param-names` | — | every method with parameters: key, names in order (vector args are keyed by them; tools/port-params.py) |
| `return-values` | — | every method returning a value: key, bool/enum/other, and `constant` (the whole body), `one` or `many` values its IL can return (tools/vector-outcomes.py) |
| `lost-nulls` | file of `node type<TAB>member path` | `key`: each path ending on a type the old probe tap always wrote as null, with the member and its C# type; `read`: each method reading such a member, and whether the save, the prefab or only the call tells its value (tools/vector-lost.py) |
| `reads-by` | file of `method key<TAB>type of this<TAB>entity types around it` | the member names it can read, those it reads only through an override on another object, and `1` if it can call a delegate, whose reads aren't followed (tools/vector-reads.py) |
| `enum-paths` | file of `node type<TAB>member path` | each path ending on an enum, with its defined bits or values (tools/vector-reads.py) |

- Keys are `index.json` keys. A type matches by full name (nested `/` or `.`) or any trailing part
  of it; parameter types by full name, short name or C# alias (`int`, `float`, …), and a name
  without `<…>` matches any generic arguments. No parameter list matches every overload.
- Sites inside lambdas, local functions and state machines are reported as their owner's, the same
  folding as hashing. `callees` includes the folded bodies.
- `convars`: name is `<Factory>.<Name ?? member>` lowercased (as `ConsoleGen` registers it); help
  and `Default` from the attribute, else the constant the static `.cctor` stores (or the field a
  trivial static getter returns). `!gen` marks a name absent from `ConsoleGen`'s strings.
- `rpcs`: guards are the method's `RPC_Server.Conditional` attributes with their arguments. The wire
  id is `StringPool.Get(name)` = `StringEx.ManifestHash` (Rust.Global): MD5 of the lowercased UTF-8
  name, first 4 bytes LE. `!not-dispatched` marks a hash missing from the type's `OnRpcMessage`.
- `tools/port-callers.sh [--build B] Type::Method …`: `callers`, each with ours' `/// port:` site
  (`file:line`, blank = unported) — the waiting callers to wire after porting a callee.

## surface

`surface` writes `<repo>/data/surface/<build>/surface.json` (checked in; format in
`docs/design/BOTFARM.md` § surface.json) — the client→server wire surface, from IL only. `task surface`
runs it with `--check` for `PROTO_BUILD`.

- `messages`: the cases of `ServerMgr.OnNetworkMessage`'s switch (`beq` and `sub; switch` lowering),
  each with the first callee taking the `Message` and that handler's reads (helpers 2 levels down,
  virtual calls not followed: `RPCMessage`'s `SV_RPCMessage` → `OnRpcMessage` shows as `"?"` + `via`).
- `rpcs`: `[RPC_Server]` methods (as `xref rpcs`), `guards` as `[attribute, ctor args…, "Prop=v"]`.
  `args` = the `Network.NetRead` calls in IL order (`Read<T>` mapped to its named form, `Proto<T>` /
  `ProtoDelta<T>` → `"Proto"` + `proto`, `BytesWithSize` followed by a static `T.Deserialize(byte[])` →
  `proto` T), inlining callees that take `RPCMessage`/`NetRead`/`Message` up to 3 levels. Async/iterator
  handlers are walked in their state machine's `MoveNext`; `async` marks an `AsyncStateMachine` one. `name` = the field the value is stored to
  (hoisted locals unwrapped) or the parameter it is passed as, else `"?"`.
- `dynamic`: the read is skipped on a path that rejoins real work (a call or store), or sits in a loop
  or handler (`Surface/Cfg.cs`). Paths that skip it and only return — guard exits, async completion —
  do not count, since the payload layout is the same. Once one read is dynamic, every later one is.
  A callvirt to an overridable helper marks its reads dynamic.
- `guarded`: some path from the entry returns before the read (those guard exits); once one read
  is guarded, every later one is. rsf-server replays only unguarded reads for its kick parity.
- `console`: `ConsoleGen.All`'s `.cctor` object initializers; kept when `ServerAdmin` or `ServerUser`
  and not `RconOnly` (`Arg.HasPermission`); `admin` = no `ServerUser`. Commands: `arg.GetX(i)` /
  `ArgEx` getters with a constant index, in the `Call` delegate and callees taking the `Arg` (3 levels);
  `dynamic` = non-constant index, `FullString`, `Args` or `GetPlayerArgs`. Vars: one optional arg, the
  type `SetOveride` stores. `global` = owns the bare short name (`Index.Server.GlobalDict`, first wins).
- `--check` replays every inbound record of `out/corpus/*/tap.jsonl` against the surface
  (`Surface/Payload.cs`): message payloads through `messages`, RPC payloads (after the 13-byte
  type + entity + rpc-id header) through every candidate with that id (`Exact` / `Short` /
  `Trailing` / `Opaque`), console lines resolved as `ConsoleSystem` does and typed args parsed.
  Dynamic reads are taken once each while they fit; `Proto` = generated `Deserialize`, fields until a
  0 byte or the end.

## Port ledger

`ledger` scans `<repo>/crates/**/*.rs` for `/// port: Type.Method` (docs/server/SERVER.md), resolves
each tag against the build's index, and writes `<repo>/out/ledger/<build>.json`. Exit 1 if any tag is
unresolved, so it can gate CI.

- The tag is the first dotted token; `(P1,P2)` touching it is an overload hint (same matching as
  xref). Anything after a space is prose. `A.B.C` is method `C` of type `A.B` (full dotted name or a
  trailing part); a property name matches its accessors.
- Spellings of one method all resolve: a generic type without its arity (`TimeCachedValue.Get`),
  `T..ctor` / `T..cctor`, an explicit interface method in full (`Item.Facepunch.Pool.IPooled.EnterPool`)
  or by member (`BaseAIBrain.SleepAI`), a local function as `Outer.Local`
  (`BasePlayer.ConnectedPlayersUpdate.UpdateMetabolism`; generated, so it adds no coverage). Hints:
  spaces after commas, C# keywords or CLR names (`int`/`Int32`), arity backticks (`List`1`),
  `Type name` pairs, `params T[]`, `T?`, and a by-ref parameter without `ref`/`out`. Of overloads
  differing only in by-ref parameters (Unity's `Vector3.Dot(Vector3,Vector3)` / `(in Vector3,in Vector3)`)
  a hint without `in`/`ref` names the by-value one. Write a generic parameter without arity or
  arguments (`Prefab`, not ``Prefab`1``; rustdoc breaks on both); error messages list overloads so.
- Operators by CLR name: `Vector3.op_Equality`, `Quaternion.op_Multiply(Quaternion,Vector3)`.
- `crates/**/tests/` is skipped (macro fixtures such as `A.Ported`).
- `assemblies.json` holds the game's, Rust.Clans*, the UnityEngine modules rsf-unity ports, mscorlib,
  firstpass (TOD_*), Steamworks, Fleck and Facepunch.Unity (`Epoch`, `RealTimeSince`: DetClock rewrites it). Adding one takes a re-snapshot (`--no-source` is enough for the
  ledger); coverage % is over all of them, so it isn't comparable across that change.
- A tag naming only a type resolves to nothing (an error): `/// port: ServerMgr's …` used to port
  all 57 ServerMgr methods. Tag each method, or word a type-level note so it isn't a `/// port:` line.
- Errors: no such method/type, a type without a method, more than one type, or several overloads and no hint.
- `--report <path>`: write the json there instead of `out/ledger/<build>.json` (regress's cache key
  hashes `out/ledger`). `task port:ledger -- --report <path>` = at PROTO_BUILD; `porttags lint` runs it,
  lists every unresolved tag (`NEW` = on a line new since the merge base) and fails on any.
- Coverage counts non-generated methods (generated ones are folded into their owners' hashes).
- `--since <old>`: ported methods whose hash changed (re-check these ports), and tags that resolve in
  the old build but not this one (removed).

## packet

`packet <build> <system>` (`all` = every system) writes `<repo>/out/packets/<build>/<system>.md` + `.json`:
one file an agent porting that system reads instead of re-grepping the decompile. Systems are
`data/systems.toml` (format in its header). `packet <build> <Type.Method>` roots the same walk at one
method (all overloads, plus the subclasses' overrides).

- Types: `T` or `T+` (with subclasses, minus subtrees another system lists, so IOEntity+ leaves
  AutoTurret to turrets) and their nested types.
- Entry points: the types' `[RPC_Server]` methods, `[closure] entry_methods` names (ServerInit,
  Save, Load, RunJob, …), Unity messages, `Invoke`/`InvokeRepeating` targets (`ldftn` or `ldstr`
  just before the call), the system's convar commands (`convars` = name prefixes) and `entries`
  (roots called from elsewhere, e.g. `IOEntity.ProcessQueue` from `ServerMgr.Update`).
- Closure: breadth-first over call/callvirt/newobj/ldftn of a method and its folded lambdas, Assembly-CSharp
  only (Unity and the Facepunch libs are leaves), to `depth`; a callvirt also reaches the system's
  overrides. `shared` globs (BaseNetworkable, Item, BasePlayer, …) are listed as `shared` and not
  followed; methods at the bound as `frontier`.
- Per method: `ported` = a `/// port:` tag resolves to it (our file:line, as the ledger), else
  `pinned` = a `data/pins.toml` `[pins]` glob matches (its outcome comes from a replay pin section), else `unported`;
  decomp `file:line` (text search of the ilspycmd project, overload by parameter count; a file
  without a line = not found); fields read/written (`ldflda` = both); RNG draw sites (calls into
  UnityEngine.Random, System.Random, SeedRandom, Unity.Mathematics.Random); convars read.
  Instance reads are `Reads`, static ones (`ldsfld`) `Statics`.
- `Fields` (json only): every field read, classified for `replay probes-gen --vectors`
  (`Packet/FieldFacts.cs`): `Entity` (declared on a BaseNetworkable), `Edge` (holds entities),
  `Simple` (the tap encodes it), `Saved` (some `Save(SaveInfo)` reads it, callees to depth 2 incl.
  overrides of callvirts). `<Type.Method>` and system names may be comma-separated.
- The md never quotes the decompile; out/ is gitignored.

## census

A vanilla call count per Assembly-CSharp method, from a long bot session: which unported methods
vanilla actually runs, and how often.

- Tap mod (`tools/tap/src/CensusTap.cs`, `RSF_TAP_CENSUS=1`): a transpiler puts a counter increment
  (`Counts[token row]++`, not atomic) at the head of every patchable method; `census.json` in the
  mod dir every 60 s (`mvid`, `wall_s` since patching, process `cpu_s`, `calls`, `bench_ns`,
  `counts`: token → calls). Skipped: constructors, abstract/extern, generic, struct methods,
  `RSF_TAP_CENSUS_EXCLUDE=<type,…>`.
- Gotchas: patching happens in a `ServerMgr.Initialize` prefix, not at mod load: Harmony
  JIT-compiles each replacement at once and Mono then runs beforefieldinit static initializers,
  so at mod load `FileStorage` opened `my_server_identity`'s db before `+server.identity` applied
  and every entity Load threw. Patched struct instance methods misbehaved
  (`ByteQuadtree.Element.get_Child1` threw, killing SpawnHandler's initial fill). Calls before
  `Initialize` are not counted; callers JIT-compiled before patching keep inlined copies of small
  callees (missed calls).
- Cost: `bench_ns` = a non-inlined trivial method before/after patching; overhead ≈ calls × Δns /
  wall. That misses the inlining patched methods lose; compare process `cpu_s` against a
  `CENSUS=0` run of the same scripts (`tools/census-run.sh` prints CPU per window).
- Session: `tools/locked.sh vanilla tools/census-run.sh` (background; env in its header): a warm
  `botfarm repro` vanilla on its own install clone, cycling `data/census/*.txt` (every deployable
  via `debug.spawn_all_deployables`; heli, supply drop, cargo, CH47, Bradley) and every bot
  template, `--reset` per window; ends with `out/census/<build>.raw.json`.
- `census <build> <raw.json>` → `out/census/<build>.json` (every called method: calls, folded
  lambda calls, status, systems) and `.md` (per system, unported by calls). A method belongs to the
  systems whose types declare it, else to the one system whose closure reaches it; helpers several
  reach go to "no system".

## emit

`emit <build> [<Type.Method>…] [--crate <c>] [--to <dir>] [--bind <dir> --bind-type <ty>] [--ilast]`
(pilot; design and results in research/emit/DESIGN.md, PILOT.md): vanilla bodies → Rust fns over
generated per-type traits, from the decompiler's ILAst (`Emit/`).

- Targets: the keys given, plus every `/// port:` tag under `crates/<c>/`, plus `--keys <file>` (one
  method key per line, census spelling `T::M(sig)`). `tools/emit-census.sh` emits the whole census and ranks its `todo!`
  constructs by vectors (`tools/emit-blockers.py` → out/translator/blockers.md). `RSRE_EMIT_PROGRESS=N`
  prints every Nth key to stderr (finds a hang). `RSRE_EMIT_WHY=<substring>` prints the ILAst and stack
  behind each matching `todo!`; `RSRE_ALIAS_DEBUG=1` prints each by-ref alias verdict (Emit/FieldAlias.cs).
- Output `out/emit/<c>/` (default; untracked, never committed until approved): `emitted.rs`,
  `traits.rs`, `table.rs` (vector harness rows), `report.json`, and with `--bind` `defaults.rs` (empty
  impls for every trait the binding dir has no `impl T_X for` of; bound members are found by text
  scan, so write impls out, not through macros).
- Anything not translated exactly is `todo!("emit: <construct>")`; the summary ranks them.
- `--ilast`: dump each target's ILAst instead (what the translator sees).
- Unity math goes only to tagged rsf-unity fns (`UnityMap`); tag a property's accessor
  (`Ray.get_origin`) or name the setter fn `set_…`.
- rsf-io pilot: `tools/emit-io.sh` → `tools/emit-check.sh` → `tools/emit-ab.sh` (emitted vs hand on
  every io vector; `--features emit`).
- rsf-server: `tools/emit-server.sh` emits every tag and type-checks it (`tools/emit-check`);
  `task emit:gen` (`tools/emit-gen.sh`) emits every fn the server vector suites name plus the live
  wrappers' into the committed `crates/rsf-server/src/emit/generated/` (research/emit/DESIGN.md
  § Committed, CORE.md).
- Emitter tests: `tools/rsre.Tests/EmitTests.cs` over `EmitFixtures.cs`.

## queue

`queue <build> <system|Type.Method>` (`task port:queue -- …`, build = `PROTO_BUILD`): what to port
next, callees before callers, so a port doesn't inline or approximate an unported callee.

- Queued: unported (no `/// port:` resolves to it), not pinned, called in the census, IL with folds
  above 12 bytes, not a `[closure] shared` glob unless an entry. Seeded from the packet closure,
  then followed through queued callees past its depth bound. Not in the census = not queued: it
  skips ctors, generics and struct methods.
- Edges are direct calls only (a virtual call doesn't wait on every override). Call cycles become
  one step, `[cycle of n]`, ported together. Order: topological, callees first; among steps that
  are free, most waiting ported callers first.
- Columns: `lvl` = longest chain of queued callees below (0 = `ready`: every callee it needs is
  ported); `lines` = decompiled C# lines; `waits` = distinct ported methods calling it (ours
  inlined or approximated it); `calls` = census total; `owner` = census system, `-` = shared/none.
- `--ready` (no target = every system): only ready steps, ranked by `waits`, `--top n` (50).
