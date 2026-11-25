# PhysX stage 10: the face-landing ulp gap is scene history, not a PhysX-Custom delta (2026-11-11)

> Archived 2026-11-24: stage record; conclusions in docs/server/PHYSX.md § Results.

Answers (gitignored): `out/physx/s10/{ct,noct}-answers.txt`, two bigmap boots of
`out/physx/s10/ct-cases.txt` (rawbox-tilt, item-wood, rawbox-tilt15, pile-r1), `ct` with the
contact dump. Context: physx-stage9.md.

## Compile flags: ours already match

- `UnityPlayer.so` has no `vfmadd*`/`vfmsub*` and no VEX (`v*ps`) instructions at all, no SSE4.1;
  `rcpps`/`rsqrtps` only where PhysX's vector math asks for them. So: x86-64 SSE2, no FMA, no
  contraction possible. NVIDIA's linux CMake has no `-ffast-math` (`-O3` only).
- `PHYSX_FLAGS` (build.rs; part of the core's rebuild key) rebuilt ours with `-ffast-math`,
  reassociation only, or reciprocal only. Each one breaks the bit-exact box cases (flat, tumble,
  item-*, backpack, cd-*), so Unity compiles PhysX IEEE-strict, as ours does. Nothing to change.

## Contact dump (`RSF_DROP_CONTACTS=1` oracle, `RSF_PX_CONTACTS=1 drop-spike --contacts`)

`DropContacts.cs` (Physics.ContactEvent with providesContacts on the case's bodies) and the shim's
contact report (`cpp/contacts.cpp`, `rsf_physx::contacts`) print position, normal, separation and
impulse per point and step. Report flags do not change our results.

## Findings

1. **Vanilla is not reproducible across boots on these cases.** rawbox-tilt (25°) gives three
   different trajectories from step 8 on in three boots (drop-answers2, noct, ct). pile-r1's
   wood split from ours at step 9 by 24 ulp in the s9 boot. In both s10 boots (which agree with
   each other) it is **bit-exact through step 36**, and so are its contacts. The stage-9
   "first face-down terrain landing" gap is the s9 boot's own variance. item-wood and tilt15
   are identical in every boot.
2. **The cause: other actors in the scene.** PhysX 4.1 (DyDynamics.cpp) rolls small islands into
   one solver task. Four independent contact pairs go into one SIMD block (`createFinalizeSolverContacts4`,
   `solveContact4`), whose results differ by ulps from the one-pair path. Padding to the longest
   lane makes a lane depend on its partners. `drop-spike --partners 3` (three awake boxes far
   away) moves the wood from exact to step 9, 25 ulp: the same size as the stage-9 gap. The
   task also runs the maximum iteration count of its bodies. Partners with 4–10 position
   iterations move the wood by millions of ulps, so vanilla's batch used 3/1.
3. **A dynamic pair's body order depends on RigidSim IDs.** `createShapeInteraction` makes the
   body with the higher RigidSim ID body A (statics are always B). IDs come from a recycling
   pool. At pile-r1 step 37 (wood meets stones), vanilla reports (wood, stones) and we report
   (stones, wood): normal flipped, point on the other shape. `--free-ids 1` frees one ID after
   the wood joins, so the stones reuses a lower one. Then the order matches and the pair's
   geometry is exact. Impulses still differ, and the wood-terrain separations of that step are
   ~6e-5 m larger in ours, with positions and normals exact (open).

## Consequence for the server

The gap cannot be patched in PhysX. A body's bits depend on (a) which other awake bodies vanilla
solves in the same task (every dynamic Rigidbody in the world, in island order) and (b) the
RigidSim ID history (every actor created and released, LIFO reuse). Exact piles need ours to
create and release actors in vanilla's order, including entity statics. Oracle cases should run
in a quiet world, one per boot, with the boot's awake-body count logged.
