# rsre emit: design

`task rsre -- emit <build> [<Type.Method>…] [--crate <c>] [--bind <dir> --bind-type <ty>]` turns vanilla
method bodies into Rust fns written against generated per-type traits. Output goes to
`out/emit/<crate>/` (untracked): `emitted.rs`, `traits.rs`, `table.rs` (vector harness rows),
`defaults.rs` (empty impls for unbound traits), `report.json`. Code: `tools/rsre/Emit/`. Runtime: `crates/rsf-emit`.
Pilot binding: `crates/rsf-io/src/emit/`. Results: PILOT.md. ECS binding (BaseEntity/BasePlayer):
`crates/rsf-server/src/emit/`, CORE.md.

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
- An f32 IL local the decompiler inlines would lose its store's rounding. `IlAstLoader` wraps each
  store to such a local in `conv.r4` before the transforms, so the rounding survives inlining.
  FloatLocals.cs refuses the body only if a wrap is still lost.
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
- Game and BCL structs are handles too, and each handle is a value: the binding must never let two
  handles share mutable state. A field store on a struct is functional:
  `set_T__f(this, v) -> Self::R` returns the new struct, and the emitter writes it back to the
  place that held the old one (local, field, array element), recursively. A struct `this` is that
  value; an in-place `.ctor(addr, …)` makes the place take the new value. `default(S)` is
  `cx.default_of("S")`.
- Unity values (`UnityValues` in RustTy.cs) are Rust values: `Vector3`/`Quaternion` from
  rsf-physics, and `Vector2`/`Ray`/`Bounds` from `rsf_unity::unity::structs`. `Matrix4x4` is
  `[[f32;4];4]`. The emitter maps their private fields (`m_Origin` → `origin`). Their members go to
  tagged rsf-unity ports only (UnityMap); an untagged member gets `todo!`. `Vector4`/`Color` are
  `Vec4`/`Color` (`rsf_unity::unity::color`). Other Unity structs (RaycastHit, LayerMask) are handles.
  `v.P op= x` on a Unity value calls the tagged getter, then the setter on a copy, and stores the
  copy back. `Mathf.Min/Max(params T[])` is Unity's managed loop over the array handle.
- Managed math helpers Facepunch wrote (Vector3Ex, Mathx) with no rsf-unity port are emitted like
  any game fn and called directly (`emit_X(cx, …)`). The run adds each one to its targets.
- `Nullable<T>` is `Option<T>`. `HasValue` is `.is_some()`, `.Value` panics as vanilla throws,
  and `GetValueOrDefault` is a match. Lifted operators match `(Some, Some)`. Lifted `==` is true on
  `(None, None)`; any other lifted compare is false when either side is null. Lifted arithmetic
  and conversion yield `None`, and a wrapped f32 rounds where the Nullable stores it.
- `?.` chains: the decompiler's `nullable.rewrap` is a labeled block, and each `nullable.unwrap`
  breaks out of it with the null of the chain's type (`None`, `C::null()` or `()`). `??` is a match
  on the left side. With a non-nullable fallback the result is the stack type, so it stays wide.
- Boxing is `cx.box_("T", v)` (generic over the value); `unbox.any` is `cx.unbox::<T>("T", o)`.
  `newarr` is `cx.new_arr("Elem", len)`; initializers then store each element.
- Constrained calls: a reference or generic `T` calls through the reference. A value type's own
  override takes the value. Otherwise the value is boxed and called virtually, as the IL
  specifies. A primitive receiver is a value (`this: i32` on `T_System_Int32`).
- By-ref arguments: a local is `&mut local`. Any other place (field, array element) is copied in
  and out around the call. The arguments evaluate in order, every copy loads after all of them,
  and the stores follow the call. A temporary's address is always copied. A place is copied only
  when the callee can't see it mid-call:
  - the callee lies outside the main assembly (it can't name the field; its callbacks into game
    code are trusted), or
  - FieldAlias.cs proves no method the callee can reach names the field. It walks calls, static
    constructors, virtual overrides, and BCL callbacks. A delegate fails the proof.
  Anything else gets `todo!`. A callee that throws after writing the place skips the store back.
  That only shows under a `catch`.

Each vanilla declaring type gets `trait T_<Type>: Core`:

- field getters and setters (`IOEntity__currentEnergy`, `set_IOEntity__currentEnergy`),
- static fields without `this`,
- methods named after their mangled key. Overloads append their parameter types; generic
  instantiations append their type arguments.
- A `call` (not `callvirt`) of a virtual method is `…__nv`: the base implementation, as written
  in `base.X()`. A struct's method is final, so a `call` to it is never `__nv`.
- A delegate type `D` has `D__closure(Box<dyn FnMut(&mut Self, args) -> ret>) -> Self::R`
  (§ Lambdas).

Every member has a default body, `unbound("T.m")`, which panics with the `emit-unbound:` prefix;
the vector harness counts that as a skip. A binding writes `impl T_X for Cx` once per vanilla
type (field → component or index, call → our port or the emitted fn). `--bind` scans those impls
and generates empty ones for the rest. `Core` covers `null`, `isinst`/`castclass` (by reflection
name), array `len`, string literals, method-group delegates, `box_`/`unbox`, `new_arr` and
`default_of`.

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
- A vanilla `throw` panics with `vanilla throws: <T>`, and so do the emitter's own throws
  (`Nullable.Value`, `Math.Abs`). `try/catch` runs the body in `rsf_emit::rt::try_`, which turns
  a panic into its message. `emit-unbound` and `todo!` panics pass through, so they still count as
  skips. Each `catch (T)` compares the message to `vanilla throws: T`. `Exception` and `object`
  catch everything. An unmatched message re-panics, and `throw;` re-panics the caught one. A Rust
  panic such as a division by zero has no vanilla type, so only `catch (Exception)` takes it.
  Exception filters and `fault` get `todo!`.

## Lambdas

A lambda (an `ILFunction` of kind Delegate) is a `Box<dyn FnMut(&mut C, …) -> R>` handed to the
delegate type's `__closure` member. Its body is translated by a child Translator that shares
names, temps and traits. A captured variable that either side stores becomes
`Rc<Cell<T>>`: every read is `.get()`, every write `.set()`, and the closure moves in a
`.clone()`. A captured variable that is never stored is copied in. `Core::R` is `'static`, so a
closure inside a generic fn compiles. Closures with by-ref or unsupported parameter types get
`todo!`.

## Unsupported means `todo!`

Anything the emitter cannot translate exactly raises `Unsupported(construct)` at the statement
where it occurs, and the statement becomes `todo!("emit: <construct>")`. This covers exception
filters, `yield`, `await`, deconstruction, multi-dimensional arrays, checked arithmetic, and any
Unity member without a tagged rsf-unity port. The fn still compiles. The report counts methods
with at least one `todo!` and ranks the constructs. `RSRE_EMIT_WHY=<substring>` prints the ILAst
statement and the stack for each matching construct.

## Committed

The user approved committing emitted bodies (2026-12-08): a mechanical translation, like the lifted
UnityPlayer code. Never C# text in tracked files, comments included.

- **Generated:** `crates/rsf-server/src/emit/generated/` (`traits`, `emitted`, `defaults`, `field_bind`,
  `proto_bind`, `table`). Never hand-edit: `task emit:gen` (`tools/emit-gen.sh`) rewrites it from the build's
  IL. The set is every fn the `data/vectors/server` suites name plus every `/// port:` tag under
  `src/emit/live/`; one set, so the hand binding compiles against one trait surface. The emitted fns are
  generic, so only the ones a wrapper calls are compiled to code; the vector harness (`harness.rs`, the table)
  stays behind `--features emit`.
- **Live wrappers:** ported code never names `emit_*`. It calls the wrapper in `src/emit/live/<area>.rs`,
  which carries the `/// port: T.M — emitted` tag and `#[crate::probe::hit]`. porttags and coverage see
  the wrapper like any other port, so `porttags lint`, the census and `port:queue` count it.
  `generated/` has no `/// port:` lines (`/// emit:` headers).
- **Binding:** the same `EcsCx` and `bind/` the vector harness uses. A caller holding only `&World` uses
  `EcsCx::shared`; a member that writes the world is then `unbound` (a panic), never a no-op, so a live
  wrapper only gets a shared cx when its tests and vectors show it reads.
- **Adding a fn:** write its wrapper (tag, `#[hit]`, the Rust signature callers want), run
  `task emit:gen`, and bind every member its body reaches on the live path: a live `unbound` panics.
  Vectors or a `Vector-Skip` as for any port; wiring is a behaviour change (byte A/B).
- **Replacing with a hand port:** move the tag and `#[hit]` to the hand port (or give the wrapper the hand
  body), delete the wrapper, run `task emit:gen` (the fn leaves the set unless a vector suite names it,
  where the harness then checks the hand port against it: CORE.md).
- **State:** an emitted body's statics and fields live where the hand ports keep theirs (a field on an
  existing resource or component); never a new Resource or component (bevy order).

## Gates

- `tools/rsre.Tests/EmitTests.cs` asserts the exact Rust for each shape in `EmitFixtures.cs`.
- `tools/emit-server.sh` emits every rsf-server tag into `out/emit/rsf-server` (untracked) and
  type-checks it through `tools/emit-check` (copied to out/emit/check: its own workspace, so no
  tracked lockfile changes).
- `tools/emit-io.sh` / `emit-check.sh` / `emit-ab.sh` run the rsf-io pilot (PILOT.md).
