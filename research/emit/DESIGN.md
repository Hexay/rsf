# rsre emit: design

`task rsre -- emit <build> [<Type.Method>…] [--crate <c>] [--bind <dir> --bind-type <ty>]` turns vanilla
method bodies into Rust fns written against generated per-type traits. Output goes to
`out/emit/<crate>/` (untracked): `emitted.rs`, `traits.rs`, `table.rs` (vector harness rows),
`defaults.rs` (empty impls for unbound traits), `report.json`. Code: `tools/rsre/Emit/`. Runtime: `crates/rsf-emit`.
Pilot binding: `crates/rsf-io/src/emit/`. Results: PILOT.md.

## Source: ILAst, not C# text or raw IL

rsre already loads every method with Cecil (index, IL hash, callees, field reads/writes) and pins
ICSharpCode.Decompiler 9.0.0.7889. That decompiler has three layers we could emit from:

- **Raw IL** (Cecil). This is exact, but it is a stack machine with gotos. We would need to rebuild
  structured control flow, find which locals are which, and recover `foreach`/`using`. That is a
  decompiler's work.
- **C# AST.** It reads well, but the C# printer hides IL facts that decide Mono's results. Implicit
  conversions are folded into the syntax, `x += y` hides the store, and the expression shape
  doesn't show where a value is held on the stack versus stored to a local.
- **ILAst after the decompiler's IL transforms** (`IlAstLoader`). This is what the C# printer
  works from. Control flow is already structured: `BlockContainer` loops, `if`, `switch`, `using`,
  `try`. Every instruction is still an IL operation and carries its type: `binary.add.f4`,
  `conv.r4`, `comp.f4.unordered`, `stloc` versus a stack slot. Calls carry the resolved `IMethod`
  (virtual or not, declaring type, substituted generic signature).

We emit from the ILAst. It needs `DecompileRun`, which is internal, so we set it by reflection.

One gap: the transforms inline single-use IL locals. Mono rounds on every `stloc` to an f32 local,
so if such a local was inlined into a comparison, that rounding is lost. `FloatLocals` compares
the IL's f32 `stloc` sites with what survives. A body that lost one gets a single `todo!` instead
of a guess.

## Floats

Mono, as Unity ships it, evaluates float32 expressions in double and rounds once per store,
argument and return (memory: unity-math; the ports in ballista/reload.rs, invoke.rs). In emitted
code:

- `Rt.Wide` is an f32 value Mono still holds in double, emitted as `f64`. Loads of f32 fields,
  locals and literals are `f32`. Arithmetic, negation and comparisons widen to f64.
- Rounding (`as f32`) happens only where the IL narrows: `stloc` to an f32 local, `stfld`,
  element stores, f32 arguments, returns, `conv.r4`.
- `conv.r8` of a wide value is a no-op (no rounding).
- Unordered compares (`clt.un`/`cgt.un`) become `!(a >= b)`.
- `conv.i4` from a float is `rsf_emit::rt::f_i32` (x64 `cvttsd2si`: NaN or out of range gives
  `int.MinValue`; Rust's `as` saturates).

Unity math never goes through a binding and is never written from memory. `UnityMap` reads
rsf-unity's own `/// port:` tags; the fn after each tag is the target. A Unity method with no tag
becomes `todo!("emit: unported Unity built-in …")`. The fix for that is a port in rsf-unity,
which every crate then shares.

## Integers

The evaluation stack is `i32`/`i64`. Small types widen on load and truncate on store, as IL
does. Add/sub/mul are `wrapping_*`; shifts are `wrapping_shl`/`wrapping_shr` (C# masks the
count); unsigned operations cast to u32/u64. Division by zero and `MIN / -1` panic, where
vanilla throws.

## Values and bindings

- Every reference (entity, slot, collection, string, delegate) is an opaque `C::R` from the
  binding.
- Game and BCL structs are handles too: a field read through a struct address asks for
  `T__f__ref`.
- Unity `Vector3`/`Quaternion` are rsf-physics values. Other Unity structs and `Nullable` get
  `todo!`.
- The binding has to treat a struct handle as a value. Copying a handle aliases it, which is
  exact only while nothing mutates a copy. This holds for enumerators, `IORef` and
  `FlagsUpdateScope`.

Each vanilla declaring type gets `trait T_<Type>: Core`:

- field getters and setters (`IOEntity__currentEnergy`, `set_IOEntity__currentEnergy`),
- static fields without `this`,
- methods named after their mangled key. Overloads append their parameter types; generic
  instantiations append their type arguments.
- A `call` (not `callvirt`) of a virtual method is `…__nv`: the base implementation, as written
  in `base.X()`.

Every member has a default body, `unbound("T.m")`, which panics with the `emit-unbound:` prefix;
the vector harness counts that as a skip. A binding writes `impl T_X for Cx` once per vanilla
type (field → component or index, call → our port or the emitted fn). `--bind` scans those impls
and generates empty ones for the rest. `Core` covers `null`, `isinst`/`castclass` (by reflection
name), array `len`, string literals and method-group delegates.

Every call into the binding hoists its arguments into ordered `let` temps when they touch `cx`.
That keeps C# left-to-right evaluation and satisfies the borrow checker.

## Control flow

- A single-block container is a labeled block.
- A container that loops is `'cN: loop`.
- A container with several blocks is a `match` state machine. `br` sets the state and `continue`s;
  `leave` `break`s, or returns from the function body.
- `switch` becomes `match` over integer ranges.
- `using` and `try … finally`: the body runs in a labeled block. Any branch or leave that exits
  the body records an exit id and breaks out. The finally (or `Dispose`) code runs, then a match
  replays the exit through any outer scope.
- A BCL collection enumerator's `using` has no `Dispose` call (it is a no-op).
- `lock` runs its body (one server thread).
- `try/catch` and exception filters get `todo!`. A vanilla `throw` panics.

## Unsupported means `todo!`

Anything the emitter cannot translate exactly raises `Unsupported(construct)` at the statement
where it occurs, and the statement becomes `todo!("emit: <construct>")`. This covers lambdas and
closures, nullables, `catch`, LINQ delegates, methods on primitives, Unity structs other than
Vector3/Quaternion, multi-dimensional arrays, checked arithmetic, and pattern matching beyond
`is T v`. The fn still compiles. The report counts methods with at least one `todo!` and ranks
the constructs.
