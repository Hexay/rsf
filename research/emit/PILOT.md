# rsre emit pilot: rsf-io

Design: DESIGN.md. Reproduce: `tools/emit-io.sh && tools/emit-check.sh && tools/emit-ab.sh`.
The generated code lives in `out/emit/rsf-io/` and stays untracked until the user approves
committing it. Build 26139947.

## Results

| measure | value |
|---|---|
| methods with a `/// port:` tag in rsf-io | 626 |
| translated with no `todo!` | 589 (94.1%) |
| translated at all (compiles; any `todo!` is local to its statement) | 626 (100%) |
| emitted set compiles against the generated traits | yes, 0 errors |
| fns with io vectors | 269 (3602 vectors) |
| vectors the hand port passes | 3192 |
| …of which the emitted body also passes | 1952 (61%) |
| …emitted fails | **0** |
| …emitted skips (unbound member or `todo!`) | 1240 |
| hand-port bugs found (emitted passes, hand fails) | 0 |
| emitter bugs the vectors found (now fixed) | 1 (3 fns) |

The binding covers these types: `IOEntity` with its `IOSlot`, `IORef` and process queues,
`ANDSwitch`/`ORSwitch`/`XORSwitch`, and the engine types they touch (`BaseEntity` flags,
`BaseNetworkable`, `UnityEngine.Object`/`Time`, `FacepunchBehaviour` invokes, `TimeWarning`).

- On those types: 38 fns, and the emitted body passes 1442 of the 1585 vectors the hand port
  passes (91%). 32 of the fns pass every vector.
- The remaining 143 skips have five causes: `Facepunch.Pool.Get<List<…>>` (27), `NewArr` (26),
  `IORef.Init` and `IsRootEntity` (76), a vector arg type the harness can't build (14), and two
  more unbound members.
- On the other 231 fns, whose types are unbound, 510 vectors already pass. Those bodies only
  touch base `IOEntity` members and flags.

**How a vector checks an emitted body.** The binding routes every call to the hand port of the
callee (`virt::*` for virtual calls, `base::*` for `__nv` calls). So each vector A/B tests exactly
one emitted body against the vanilla capture, with every callee hand-ported. Swapping the body is
the only variable.

**The emitter bug the vectors caught.** ILAst encodes `c ? x : 0` with the same shape as `c && x`.
The translator read three ternaries as `&&`/`||`, which broke `IOEntity.GetPassthroughAmount`
(`cachedOutputsUsed == 0 ? 1 : cachedOutputsUsed`), `Splitter.GetPassthroughAmount` and
`ElectricalDFlipFlop.UpdateOutputs`. All three failed their vectors on the first run. The fix
(`Exprs.IsBool`) checks that the right-hand side is a bool. No emitted fn fails a vector now.

**Hand-port bugs.** No vector separates the two. The read-through turned up one known
divergence: the hand port of `IOEntity.TouchInternal` drops the `PreventDuplicatesInQueue` check,
on the grounds that no IO class overrides it. The emitted body keeps the check (bound to `false`),
so it would stay right if a later build added an override. The hand ports are vector-gated
already, so finding no new bugs is the expected result. Vectors can't measure what emission buys
here: it removes a whole class of slips (a dropped branch, a reordered call, f32 rounding),
including in code no vector reaches.

**Float exactness.** `FloatLocals` refused one body,
`ElectricWaterWheel.GetOceanNoiseSpeed`. The decompiler had inlined an f32 local `V_3`, so its
rounding store was gone, and the emitter wrote a `todo!` instead of guessing. The other float
bodies (battery charge, timers, the f32 compares in `IsFlickering`) round only where the IL
narrows, and they pass.

## Binding effort

| | |
|---|---|
| bound traits | 18 (143 members) |
| binding code | `crates/rsf-io/src/emit/bind/` ≈ 750 lines, 5 files |
| `IOEntity` | 73 of 125 members: 1–3 lines each; fields map to `Node` fields, calls to `virt`/`base`/`conn` |
| one gate type (`XORSwitch`) | 12 members, ~40 lines, ~10 minutes |
| harness and runtime | `rsf-emit` (Core, `unbound`, x64 float→int), `emit/harness.rs` (vector → call table), `tests/emit_vectors.rs` |

The binding is mechanical. The decisions it needs are about which handles exist:

- what a reference is (`H::Node` / `Slot` / `SlotRef` / `Queue` …),
- where struct state lives, since a struct copied by value can't carry an enumerator position
  (`IoCx::cursors`),
- which vanilla statics are convars.

Each of these comes up once per subsystem, not once per method. Roughly, a new type with only
fields costs about 3 lines per member, and a type whose methods forward to existing ports costs
about 3 lines per method.

## Gaps, ranked by methods blocked (rsf-io)

| construct | methods | fix |
|---|---|---|
| `NewArr` | 5 | arrays as handles: `Core::new_arr<T>(len)` plus per-element traits; small |
| `Nullable<T>` (rewrap, returns, fields, lifted compare) | 9 | `Option<T>` for primitive `T`; medium |
| lambdas/closures, `LdFtn` | 4 | needs a closure model; leave these as hand ports |
| by-ref `LdFlda` arguments, struct addresses | 4 | `&mut` through a field place; medium |
| unported Unity built-ins | 9 | port them in rsf-unity (Quaternion.Euler/LookRotation/identity, Vector3.one, Mathx.Lerp, Mathf.Min(int[])); shared win |
| pattern subpatterns, constrained calls, handle-struct `default` | 5 | case by case |

## Recommendation: GO, as a body generator alongside hand ports

Generating bodies beats hand-porting for breadth:

- Every rsf-io port compiles from vanilla's IL with no hand edits. 94% contain no `todo!`.
- Every emitted body the bindings reach passes the same vectors as its hand port.
- The marginal cost per new type is the binding, about 3 lines per member. Hand-porting costs the
  whole body plus the debugging.

The pilot does not show that emission can replace the hand ports where they hold design state:
the `Kind` enum, the host split, frozen-clock budgets, and ECS layout. There the binding is the
port, and emitted bodies sit on top of it. Proposed workflow:

1. Port a type's state and its binding by hand: fields to components, virtual calls to a dispatch
   table.
2. Emit its method bodies into the crate (after approval to commit generated code) behind a
   per-fn switch. A vector A/B against the hand port decides, per fn, which one ships.
3. New methods are emitted first. A hand port is written only when the emitted body is a `todo!`
   or the binding can't express the method.

## Cost to extend to core

This was a dry run over every `/// port:` tag in rsf-server:
`task rsre -- emit 26139947 --crate rsf-server --to out/emit/rsf-server`, about 15 MB of output,
deleted afterwards. The log is `out/emit/server-run.log`. Nothing was compiled or bound.

- 5796 methods. 5794 translated, and 4456 of those (76.9%) contain no `todo!`. Two failed:
  `Decay.GetDecayDelay`/`GetDecayDuration` are abstract, and should be skipped rather than counted
  as failures.
- 2771 traits and 23379 members are referenced. That is the full binding surface if every body
  were emitted. In practice only the types being emitted get bound; the rest stay
  `unbound` and skip.
- Top blockers, by methods:

  | construct | methods |
  |---|---|
  | `Nullable` (all forms) | ~220 |
  | `Box` (boxing a value type) | 123 |
  | `NewArr` | 100 |
  | lambdas and delegates | 87 |
  | Unity structs (`Ray`, `Bounds`, `RaycastHit`, `Vector2`) | ~200 |
  | by-ref field arguments | 64 |
  | user-defined compound assignment (`v += w` on Vector3) | 61 |
  | `try/catch` | 48 |
  | Unity built-ins with no rsf-unity port (`Quaternion.identity`/`Euler`/`LookRotation`/`eulerAngles`, `Vector3.forward`, unary minus …) | ~170 |

Estimated agent time (one agent; the pilot took about 2 days, the emitter about 1.7k lines of C#):

1. **Emitter, about 3–4 days.** Nullable as `Option`, boxing as a handle, `NewArr`, Vector2 and
   Bounds/Ray as values, user-defined operators routed through rsf-unity, and `catch` for the
   common `try { } catch { log }` shape. These are generic and would lift coverage from 77% to
   roughly 88–90%. Lambdas stay hand-written.
2. **rsf-unity built-ins, about 1 day.** Port the ~25 missing Quaternion/Vector3 members once. This
   helps hand ports too.
3. **Bindings, per subsystem.** Core state lives in bevy_ecs components and resources, not in one
   `Io` struct, so `Cx` is a `World` (or `SystemParam`) wrapper. Handles become `Entity` plus
   component paths, and virtual calls go through the existing per-class dispatch. At the rsf-io
   rate (~3 lines per member), a mid-size subsystem with about 300 referenced members is a day.
   The first one (BaseEntity/BaseCombatEntity/BasePlayer fields, the network send path) is the
   expensive one, about 3 days, because it fixes the handle and ownership model.
4. **Vectors gate it.** Emitted bodies are only as checked as the subsystem's vector coverage;
   `emit_vectors.rs` generalises to any `Port`.

The prerequisite is the user's decision on committing generated code. Until then, emitted bodies
can only be A/B-tested from `out/`, not shipped.
