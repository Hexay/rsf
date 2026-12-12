# Mono oracle: vanilla's managed methods in-process

Spike, 2026-12-08, build 26139947. Harness: `tools/mono-oracle` (Rust). It dlopens the install's own
`RustDedicated_Data/MonoBleedingEdge/x86_64/libmonobdwgc-2.0.so`, starts a root domain over
`RustDedicated_Data/Managed`, and calls vanilla's methods by `mono_runtime_invoke`. Nothing from the
install is copied. Mono only reads the install, so no clone is needed (`RSF_MONO_INSTALL` picks
another build).

It is its own cargo workspace, because a root `Cargo.toml`/`Cargo.lock` change selects every
regress entry.

```
cargo build --release -j 4 --manifest-path tools/mono-oracle/Cargo.toml   # ~1 min cold
B=tools/mono-oracle/target/release/mono-oracle
$B check                  # recorded vanilla rows vs oracle and vs port
$B fuzz [N] [case…]       # port vs oracle on N generated inputs per case (default 200k)
$B bench [N]              # ns per call, oracle vs port
$B floatcheck             # embedded Mono vs f32-per-op evaluation on recorded rows
```

Run it from a cwd under `out/`, because a Mono crash writes `mono_crash.*` into the cwd. Exit codes: 0 =
everything equal; 1 = a mismatch or a missed row; 2 = a setup error.

## Verdict: works

- Mono starts in about 7 ms. Binding a method takes 0.03 to 7 ms; the first `Assembly-CSharp` class
  pays for that assembly's load and the static ctors.
- 9 ported fns were checked: Mathf Repeat, DeltaAngle, SmoothStep, RoundToInt, CeilToInt;
  QuaternionEx.LookRotationForcedUp; Quaternion.eulerAngles; BallistaGun.ClampPitch and ClampYaw.
  Over 22,341 recorded vanilla rows, the oracle matched bit for bit on every row. The rows come from
  `data/oracle/*.jsonl` (the live-server oracle) and MathOracle's
  `crates/rsf-unity/src/unity_math_cal.json`.
- Fuzz: 1M inputs per fn (NaN, ±inf, ±0, denormals, halves, ±3 ulps around integers and
  90°/180°/360°, extremes). 10M calls took 5.1 s in total. Result: **no value mismatch in any port**.
  The one difference was a NaN's bits in `mathf::smooth_step`, since fixed (§ rsf-unity sweep).
- Instance methods work on objects that `mono_object_new` creates with no ctor. Fields are set
  through `mono_field_set_value`, and struct `this` (Quaternion.get_eulerAngles) works too.
  BallistaGun and ORSwitch are full BaseEntity → BaseNetworkable → MonoBehaviour chains, and their
  static ctors ran under the routed icalls listed below.

## Float check: confirmed, with one gotcha

Vanilla rounds a float expression once, when it is stored; it does not round each op. With the
default options, Unity's Mono does **not** reproduce that. The `float32` JIT optimisation is on by
default, and then every op rounds to f32. On recorded rows:

| runtime | Repeat (2,498 rows) | SmoothStep (3,135) | DeltaAngle (2,060) |
|---|---|---|---|
| embedded Mono, `-O=-float32` | 0 misses | 0 | 0 |
| embedded Mono, default opts (`RSF_MONO_FLOAT32=1`) | 469 | 1,085 | 0 |
| CoreCLR (.NET 10, the same `UnityEngine.CoreModule.dll` by reflection) | 469 | 1,085 | 0 |
| Rust f32-per-op restatement | 469 | 1,085 | 0 |

`UnityPlayer.so` carries the literal `-O=-float32` and hands it to `mono_jit_parse_options`, so the
harness does the same (`mono.rs`). CoreCLR misses exactly the rows that per-op f32 misses, so the
brief's claim holds: only Mono with Unity's options reproduces vanilla. Example: Repeat(-574.6,
57.08) gives `42552823` in vanilla and `42552820` under CoreCLR.

## rsf-unity sweep (fix-monooracle2)

`unity_cases.rs` covers 100 managed rsf-unity ports: Mathf; Vector2 and Vector3 (operators,
Dot/Cross/Angle/SignedAngle, Lerp, MoveTowards, Project/ProjectOnPlane, SmoothDamp, Min/Max);
Plane's ctor; Quaternion's Dot, ==, *, Angle, RotateTowards, normalized, Euler and
LookRotation(fwd); Mathx.Lerp; Vector3Ex; QuaternionEx.LookRotationNormal. Each was fuzzed with
200k inputs, and the four fixed ones (below) with 1M more. Every bit counts, NaN payloads included.
A port panic counts as agreeing with a vanilla exception (Mathf.Abs(int.MinValue)).

**Value mismatches.** All of these are now fixed except `lerp` and `inverse_lerp`.

| port | vanilla | fix |
|---|---|---|
| `unity::project` (Vector3.Project) | `Dot(v,n)/num` is a float local, rounded before the products | fixed; was 1-ulp off on 39% of inputs |
| `unity::signed_angle_v` | `Mathf.Sign(NaN)` is -1; the cross terms are wide float locals | fixed: `cross_v` + `mathf::sign` |
| `mathf::lerp` | Mathf.Lerp evaluates wide: that is `lerp_exact` | **not changed**: 12% of inputs differ |
| `mathf::inverse_lerp` | likewise: that is `inverse_lerp_exact` | **not changed**: 7.6% differ |

`lerp` and `inverse_lerp` are f32 restatements of the same vanilla methods. Their callers are
rsf-server metabolism (`update.rs`, `environment.rs`, `attribute.rs`, `radiation.rs`), combat
`fall.rs` and `wound_recovery.rs`, `deep_sea_life.rs`, `shore_drift.rs`, cargo
`harbor_proximity_port.rs`, and rsf-npc `npc_player.rs`. Making them exact changes those systems'
outputs, so it needs its own full A/B. That is a decision for main.

**NaN bits** (the rest of the DIFF rows; values are equal). `smooth_step` and `ln` are fixed: 0
diffs in 2M and 1M inputs. `ln` of a negative is +NaN in vanilla and -NaN in Rust, which was 45% of
`ln`'s fuzz inputs. The others fall into two classes:
- **A signalling NaN passes through unquieted.** In Mono every float load is a `cvtss2sd`, which
  quiets it. Affected: `clamp01`, `clamp`, `floor`, `ceil`, `abs`, `max`, `min`, `move_towards`,
  `smooth_damp`, Vector2/Vector3 `neg`, `min` and `max`. About 1.3% of fuzz inputs.
- **Which NaN wins.** SSE keeps the first NaN operand in evaluation order. A NaN made from non-NaN
  operands (inf·0, inf−inf) is the default -NaN `ffc00000`. LLVM may commute f64 ops, and Rust
  makes no promise about NaN bits. Affected: `lerp_exact`, `lerp_unclamped`, `lerp_angle`, Vector2/Vector3 `dot`,
  `magnitude`, `sqr_magnitude`, `distance`, `angle`, `signed_angle`, `cross`, `scale`, `lerp`,
  `project`, `project_on_plane`, `smooth_damp`, `plane3`, Quaternion `dot`, `mul`, `rotate`,
  `normalized`, `mathx_lerp` (2.9%) and `mathx_lerp_v`, `magnitude_xz`, `distance_2d`, `reflect`.
  Mostly 0.01–0.3% of inputs.

The fix for both classes is `rsf_unity::wide::Wide`: a double with Mono's load, store and SSE NaN
rules, written in vanilla's operand order (`smooth_step` uses it). Converting a port means
replacing its `wide(x)` f64 arithmetic with `Wide` ops, mechanically, about 50 fns. Each op gains one
NaN branch. A NaN reaches the wire only from client-sent floats, so this is parity hygiene and
not a replay mover. Worth doing in one pass, with the oracle as the check.

## Engine-call coverage

An icall that is not routed throws `MissingMethodException`. The run reports it as a vanilla error,
and the Mono log names it ("cant resolve internal call to …"). Routed today (`icalls.rs`): the 13
Quaternion and Vector3 icalls that rsf-unity ports natively (LookRotation, ToEulerRad,
FromEulerRad, Inverse, Slerp, SlerpUnclamped, Lerp, LerpUnclamped, AngleAxis, FromToRotation;
Vector3 Slerp, SlerpUnclamped, RotateTowards), plus `Animator::StringToHash_Injected` (CRC-32 of the
UTF-8 name, which BaseEntity-family static ctors need).

Size of the surface: the decompiled `extern` declarations number 3,831 in UnityEngine.CoreModule,
519 in Physics, 696 in Animation, 230 in Terrain and 195 in AI. A server fn reaches a small part of
that. Any method that is pure managed code (Mathf, Vector3, operators, most of Assembly-CSharp's
arithmetic and field logic) needs nothing.

Where the native half is routed to our port, the oracle checks only the managed half against our
port; the native half is checked by MathOracle and native-oracle rows. Another option would route
icalls to `UnityPlayer.so` itself, by offset, the way `tools/unity-native/physx_oracle.c` does. The
harness never loads UnityPlayer.so, so the routed icalls are as trustworthy as the rsf-unity fns
behind them.

## Cost per call

Measured on the devbox with `bench 1000000`:

| path | ns/call |
|---|---|
| `mono_runtime_invoke`, a scalar static (Repeat, RoundToInt) | 250–340 |
| the same, with a Vector3/Quaternion icall (LookRotationForcedUp, eulerAngles) | 350–490 |
| an instance method with per-call field sets (ClampPitch) | 540–700 |
| `mono_method_get_unmanaged_thunk` (Repeat) | 32 |
| our port | 17–100 |

Fuzzing at runtime-invoke speed comes to about 2M calls/s per core. Most of that time is boxing the
return value and the reflection-style invoke; thunks are 8× faster when a case needs volume.

## Covering rsf-server systems: what it would take

1. **State in, state out.** An entity method reads and writes fields of `this` and of objects it
   reaches. The harness sets flat fields. A real system needs an object-graph builder: create the
   entity, its `ItemContainer` and `Item`s, its `ItemDefinition` and `ScriptableObject` properties,
   and `children`. It also needs a reader that walks the same member paths the vectors record (the
   `pre`/`post` node shapes in `data/vectors/*.jsonl`). The vector harness already names those
   paths, so the builder would replay a vector's `pre` into managed objects; rsf-vectors already
   parses that.
2. **Engine stubs by need.** Route each icall that a system's methods transitively reach to its
   port, the same mapping rsre emit's binding uses (`crates/rsf-server/src/emit/bind/`,
   research/emit/CORE.md). The first wave would be Time.time/deltaTime (from the vector), UnityEngine.Random
   (a seeded stream like RNG census pins), Transform position/rotation/parent (a side table keyed
   by `m_CachedPtr`, which a UnityEngine.Object's identity hangs on), `Object.op_Equality` and
   `IsNativeObjectAlive` (both need `m_CachedPtr` non-zero for a live object), and
   Physics.Raycast/Overlap (via rsf-physics). `rsre xref <build> callers` can list each system's
   icall closure before it is started.
3. **Globals.** Singletons (`TOD_Sky.Instance`, `ConVar.*`, `ItemManager` tables,
   `GameManifest`) have to be seeded. ConVars are static fields, which is easy. ItemManager needs
   `ItemDefinition`s, which come from the bundles and are better built from rsf-assets data.
4. **Fuzzing state.** Inputs become entity states, not scalars. For IO, ovens and growables, the
   `pre` shapes in data/vectors are the schema to mutate.

An estimated order of work: a vector-replay mode that drives the oracle with `pre` and compares
`post` and the return value. Pilot it on rsf-io (engine-free, flat fields, many vectors). Then
fuzz rsf-io's gates and batteries. The engine-heavy systems (AI, vehicles) need step 2's Transform
and Physics stubs first.

## Vector mode: rsf-io against vanilla

`mono-oracle vectors [-v] [fn…]` builds each rsf-io vector's `pre` as a managed object graph
(graph.rs; statics.rs, collections.rs), calls the vanilla method, reads the same member paths back,
and checks the result with rsf-vectors' own comparison, first against the recorded vector (oracle
self-check), then side by side with our port. `vector FN [N]` shows one replay. Paths the harness
can't build are reported as unmodelled, not failures, and aren't read back.

Engine side (engine.rs, vport.rs): fake `m_CachedPtr`s backed by real memory (GetInstanceID reads
it), GetComponent/transform/gameObject siblings, a parentless Transform, Time from the vector's
clock, UnityEngine.Random as rsf-io's xorshift seeded from `pre.rng`, PerlinNoise via rsf-unity,
Debug logging dropped. Gotchas are at their code sites (field owners, cctors, ref statics, v2
GC handles, dllmap for System.Native).

Self-check on the 3619 rsf-io vectors: 3101 pass. The misses, largest first: FileSystem.Load (no
asset bundles), engine icalls not stubbed (PhysicsScene.OverlapSphere, Transform
TransformDirection/TransformPoint/lossyScale, GameObject.GetComponent), Item/ItemContainer
inventories, derived properties (`healthFraction`), the `IOEntity._processQueues` dictionary.
478 vectors pass on the port and not on the oracle; all of those are harness gaps.

`mono-oracle vfuzz N [fn|type…]` (default: the logic gates and ElectricBattery). The seeds are
vectors both sides pass. vfuzz mutates scalar node fields and args, leaving wiring alone (ids,
slots, io types, powergrid stage), and runs vanilla on the result. Fields vanilla changed (before
vs after read-back) become a synthetic partial vector checked against the port. `vfuzz 200`: 335
seeds, 62217 agree, 3 differ, 4780 where vanilla threw (IndexOutOfRange in
IOEntity.UpdateFromInput on an out-of-range slot; the port skips those).

Findings, fixed in rsf-io:
- **Float to int conversions.** Mathf.RoundToInt/FloorToInt/CeilToInt and `(int)` casts give
  `int.MinValue` on x64 Mono for NaN and out-of-range values. Rust's `as` saturates. Fuzz hit:
  ElectricBattery.ChargeChanged's full-charge flag (Reserved9) at `rustWattSeconds` ≈ 3.4e38.
  rsf-io had 23 hand-written conversions; all now call rsf-unity's `round_to_int`, `floor_to_int`
  and `ceil_to_int`.

- **Signaling NaN args (fix-monooracle3).** A sNaN arg (`0xff800002`) reaches a field as
  `0xffc00002` in vanilla. `convs` nanmove confirms that `ldind.r4; stind.r4` in JIT code quiets
  it and `ldind.i4` doesn't. So every scalar float on the IL stack is quiet, and only struct copies
  (`Read<Vector3>`) keep the sNaN. Fixed at the wire: `rsf_cast::f32_load` in rsf-net's
  `f32()` read and write and rsf-proto's `read_f32`/`f32`. The rsf-net Vector3 read and write
  stay raw. vfuzz quiets its scalar float args, because no IL caller can pass a sNaN.
  ElectricBattery.SetCharge: 400/400.
  Not done: a sNaN inside a raw Vector3 is quieted the moment vanilla uses a component,
  even in a plain copy. Ours quiets it only in arithmetic. Fixing that means matching every
  component copy, not just the boundaries.

## System.Random and Guid (fix-sysrandom)

`mono-oracle sysrandom N`: Unity's mscorlib ships the legacy Knuth subtractive `System.Random`
(MSEED 161803398), not .NET 6's xoshiro. rsf-unity `dotnet_random` / `dotnet_guid` match it. The
edge seeds, DetClock's seeds for DET_SEED 1 (n ≤ 200) and N random seeds each run a call script
(Next ×120 or ×20, Next(max), Next(min,max) on both range paths, NextDouble bits, NextBytes).
The guid check is `new Guid(bytes).ToString("N")`. NewGuid uses `Interop.GetRandomBytes`, not
Random; only its version/variant bits are checked. N = 200000: 7,055,620 calls, 0 mismatches.

## Engine stubs ranked by the ports they unlock

`tools/mono-oracle/stubrank.py out/packets/26139947` (after `task rsre -- packet 26139947 all`).
A ported fn's needs are the engine families among its own and its packet descendants' Externals,
minus the math already routed; a lower bound (shared globs and the frontier aren't followed).
Of 5188 ported fns in build 26139947's packets, 3497 need no stub. Adding families greedily:

| + family | unlocks | total |
|---|---|---|
| Transform (position/rotation/parent, TransformPoint/Direction) | 420 | 3917 |
| Time | 194 | 4111 |
| GameObject/Object (activeSelf, name, Destroy, op_Equality on live objects) | 167 | 4278 |
| GetComponent / TryGetComponent | 216 | 4494 |
| Physics (Raycast/Overlap/colliders, via rsf-physics) | 209 | 4703 |
| Random | 183 | 4886 |
| other engine | 201 | 5087 |
| NavMesh, Animation | 101 | 5188 |

Transform dominates every big system (fns needing it: ai 196, events 201, vehicles 167,
electricity 159). Vehicles is the one system where Physics matters as much (106). The vector
self-check's misses agree: OverlapSphere, TransformDirection/Point and lossyScale are its
largest engine gaps. Time, Random, GetComponent and a parentless Transform already exist in the
vector mode (vport.rs, engine.rs). Transform's hierarchy is in transform.rs (fix-monooracle3):
parent and children, local and world pose, scale, the Transform*/InverseTransform* family and
SetParent. It runs rsf-unity's chain math. The self-check went from 3101 to 3107/3619: rsf-io's
vectors seldom reach a parent. Physics is next.

## Rules this harness keeps

- Reads Mono and assemblies from the install at runtime. No Facepunch code or binaries are tracked,
  and logs print only input/output bits.
- One process, one domain. Mono can't be re-initialised, so the cases run in one binary rather than
  in cargo tests, which would run on several threads.
