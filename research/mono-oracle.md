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
  The one difference is a NaN's bits in `mathf::smooth_step` (below).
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

## Mismatches found

- `rsf_unity::mathf::smooth_step` (port: Mathf.SmoothStep): the NaN that comes out can differ in
  bits when two inputs are NaN. 1,770 of 1M fuzz inputs hit it, e.g. from `ffc00000`, to
  `7fc00002`, t `007fffff`. Vanilla returns `to`'s NaN (`7fc00002`, the first operand of
  `to * t + …`); ours returns `from`'s (`ffc00000`), because LLVM reordered the commutative
  f64 ops. No value differs. This matters only if such a NaN is serialised. Rust does not guarantee
  which NaN comes out, so a fix would need the order pinned (e.g. by testing for NaN explicitly).
- Nothing else. The ports with recorded rows were already exact on those rows; the fuzz adds edge
  inputs the captures never hit (NaN, out-of-range ints, `forward == up` within an ulp, swapped
  or NaN gun clamps).

## Engine-call coverage

An icall that is not routed throws `MissingMethodException`. The run reports it as a vanilla error,
and the Mono log names it ("cant resolve internal call to …"). Routed today (`icalls.rs`, each to
rsf-unity or a one-line port):

| icall | target |
|---|---|
| `Quaternion::Internal_LookRotation_Injected` | `rsf_unity::unity::look_rotation` |
| `Quaternion::Internal_ToEulerRad_Injected` | `rsf_unity::unity::to_euler_rad` |
| `Animator::StringToHash_Injected` | CRC-32 of the UTF-8 name; BaseEntity-family static ctors need it |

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

## Rules this harness keeps

- Reads Mono and assemblies from the install at runtime. No Facepunch code or binaries are tracked,
  and logs print only input/output bits.
- One process, one domain. Mono can't be re-initialised, so the cases run in one binary rather than
  in cargo tests, which would run on several threads.
