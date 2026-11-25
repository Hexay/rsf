# PhysX stage 13: Unity's broadphase is not NVIDIA's; pile-r1 bit-exact end to end (2026-11-11)

> Archived 2026-11-24: stage record; conclusions in docs/server/PHYSX.md § Results.

Answers (gitignored): `out/physx/s13/bp{1,2,3}-answers.txt`, three bigmap boots of pile-r1
(`pile-cases.txt`, `RSF_DROP_IDS=1 RSF_DROP_CORE=1 RSF_DROP_QUIET=…`). Context: physx-stage12.md.

## Probe (`tools/truth/src/PxBounds.cs`, on every `core` line)

- `bp cd … b …`: the shape's entry in Sc::Scene's contact-distance and bounds arrays, found by
  content (`bpscan`: Scene+2088 / +2080, 16 bytes after ours), plus `fl` (rigid flags, solver
  iterations) and `v` (linear/angular velocity) from the PxsBodyCore.
- `bpmgr`/`bpobj`: the AABBManager (the Scene pointer whose object holds both arrays) and every
  polymorphic object it points to, with vtable slots relative to UnityPlayer.so.

## Findings

1. **Contact distances and bounds are ours, bit for bit**, every step (speculative inflation
   `0.01 + |v|·dt + |ω|·dt·r` included). Same flags (`0x01030020`: speculative CCD, 3/1 iterations).
   The early pair is not an inflation.
2. **Unity's broadphase is its own.** The AABBManager's broadphase has vtable 0x2221480, whose
   `getType` returns 4. Stock 4.1.2 has types 0–3; PhysX-Custom adds `BpBroadPhaseBVH.cpp` and
   `BpBVHTree.cpp` (source paths and `BpBVH.*` profile zones in the binary). Its update
   (UnityPlayer.so 0x1ffacd0–0x1ffb5ff) works like this:
   - The tight box is `bounds ± contactDistance`, IntegerAABB-encoded, widened by one 16-step of
     that encoding, and decoded.
   - Statics store the tight box. Dynamic and kinematic shapes store a fat box: tight
     ± `m = min(0.05, 0.125·max extent)`, set on add.
   - An updated dynamic keeps its stored box while the tight box stays inside it, and refits to
     tight ± m when it leaves. A second refit, when the stored box exceeds 2× tight + 4m + 0.001 on
     an axis, sits behind a manager flag (+0x51ac). In Rust's scene it is off: with it, wood–stones
     pairs at 36; without it, all four pile pairs (35, 63, 64, 90) pair on vanilla's step
     (the rule simulated on the probe's per-step arrays).
   - Pairs come from overlapping stored boxes. A sleeping body is not updated, so the box it
     stored while falling fast keeps it fat. That is the "2× margin": wood's stored box at rest.
3. **Port** (`crates/rsf-physx/cpp/core/bvh_broadphase.cpp`, compiled into the core): build.rs
   patches a copy of `BpAABBManager.cpp` so `finalizeUpdate` passes the stock broadphase the
   stored boxes with zero contact distance. The NVIDIA tree is untouched. `RSF_PX_BVH=0` gives
   stock pairing. The narrowphase still uses the real contact distances. This applies to the
   spike and the server (`+rsf.physx 1`).
4. **Merges in the oracle.** Vanilla's piles merge stacks (`DroppedItem.OnDroppedOn`) inside the
   step's contact callbacks. A killed body's `core` line loses its pose, and `drop-spike` now
   removes ours after that step (`Extra::gone`, `Case::gone`). In boots bp2 and cd2 both woods
   keep a pose but jump hundreds of metres at 96. A re-drop doesn't explain it: only boxed ammo has
   world-model sizes (fix-itemmerge). The cause is not read yet, and it is not modelled.

## pile-r1, quiet boots (ours with vanilla's IDs; stage 12 → now)

| Boot | stage 12 first split | now |
|---|---|---|
| bp1, bp3 (s13) | 37 | all 6 bodies bit-exact over the whole case (261 steps) |
| bp2 (s13) | 37 | exact to 96, where both of vanilla's woods jump away (as cd2) |
| s12 quiet (901 s wait) | 47 (sleep) | all bit-exact |
| s12 quiet2 | 37 | all bit-exact (wood 1 merged into wood 2 at 96) |
| s12 cd | 37 | all bit-exact but the corpse: sleep 193 vs vanilla 194, 1.5e-5 m |
| s12 cd2 | 37 | exact to 96, where both of vanilla's woods jump away |
| s12 act (31 awake bodies) | 9 | 9 (solver batching with vehicles, stage 12 § 4) |

Interaction counts (`ni`) match vanilla's on every step of bp1.

## Windows (`replay --server "+rsf.physx 1"`, stock → BVH)

- physx11/r1: items 5, < 1 cm 2 → 2, median 0.140 → 0.141 m; corpses 2, median 0.0011 m (equal).
  The window is a live server with vehicles awake.
- physx11/r2: items 5, < 1 cm 4 → 5, median 0.0042 → 0.0023 m; corpses 3, median 0.0085 m (equal).

## Next

- cd's corpse sleep step (193 vs 194).
- Contacts don't drive merges in the server yet (pins do). A merged body must leave the scene the
  same step as vanilla's.
- Live windows: awake vehicles as real bodies (stage 12 § 4).
