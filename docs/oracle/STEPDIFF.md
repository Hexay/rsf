# stepdiff — the first statement where ours and vanilla part

calldiff names the first divergent call; stepdiff names the line inside it. It replays one
vector through vanilla's own method, rewritten to log every store, and through ours with every
`let`/assignment logged, then prints the first value that differs, with the C# line beside the
Rust line and the 3 steps before it.

```sh
task stepdiff -- <Type.Method> --input <probe.jsonl>#<seq>      # the line calldiff prints
task stepdiff -- <Type.Method> --input out/<run>/calldiff.first.json
task stepdiff -- <Type.Method> --input data/vectors/…/<Type.Method>.jsonl[#<src>]
  [--depth N]      # also trace vanilla's callees N calls deep (default 0)
  [--trace TAGS]   # ours' fns to trace: comma-separated tags, `Type.*`, `*` (default the fn)
  [--fresh]        # rebuild the vanilla overlay, and build ours (not a master's traced archive)
```

Exit 0: every paired value equal. Code: `tools/stepdiff.sh`, `tools/rsre/StepTrace/`,
`tools/mono-oracle/src/step*.rs`, `crates/rsf-port/src/trace.rs`, `crates/rsf-vectors/src/step.rs`.

## Input

One vector (PROBES.md § Vectors): the call's `pre` state, args and statics; both sides replay it.
A probe record without `pre` can't be replayed. calldiff then prints the probe file that arms the
fn as a vector probe; re-run the window with it (replay/CALLDIFF.md § Hand-off to stepdiff).
`#<seq>` picks a raw probe.jsonl record by its seq, `#<src>` a vector by its src (`r2#64968` or
just `64968`; the first `#` after the file name splits, so `x.jsonl#r2#64968` works); no `#` takes the file's first vector of the fn. `calldiff.first.json` is followed
through its `input` field.

An overloaded fn resolves to the overload whose parameter count is the vector's arg count; when
counts tie, pass the full key: `task stepdiff -- 'RidableHorse.UpdateClients(System.Boolean)' …`.

Not yet rebuilt on the vanilla side: `ref` struct args (`PlayerServerStates&`) and `NativeList<T>`
(`GatherPlayersToUpdate` fails with `no overload … over the recorded args`, mono-oracle vport.rs).
Spawns are stubbed (rsre `StepTrace/SpawnStubs.cs` → mono-oracle `vport_spawn.rs`): `CreateEntity`
returns the post node vanilla made (same net id) or a fresh one of the prefab's type; its pos/rot
args aren't applied. `Spawn`/`SendNetworkUpdate*` are no-ops on those stand-ins. GameManifest's
guid→path is primed from `out/truth/<build>/prefabs.json`. The oracle ignores node `save`s, so a
transform's position and scale exist only when the probe records `transform.*` keys.

`UnityEngine.Random` runs on rsf-unity's port from the vector's recorded `rng` state; each draw is a
vanilla step (`Random.value`, `Random.Range`, …), so it pairs by value with the ours `let` holding
the same draw. `onUnitCircle` and `rotationUniform` aren't routed and still throw. The routing's
own check: `mono-oracle randcheck [N]` (vanilla's managed `Random` on fixed seeds vs vanilla rand-log
state steps and rsf-unity).

A vanilla `NullReferenceException` on a null field the pre should have held is `SKIPPED: pre
incomplete: <fields>`: the throwing method's loaded fields first, then its type's, 5 at most. A
throw after some steps compares up to it and is `PARTIAL` at best.

Ours' steps start at the call under test (rsf-server's `vector::scope`); world setup that runs the
same fn (a spawn's `ServerInit`) isn't logged.

## What it runs

1. `rsre steptrace <build> <Type::Method> --to out/stepdiff/<build>/<fn>`: a Cecil copy of the
   method's assemblies where each stloc/starg/stfld/stsfld, auto-property setter and `ret` also
   passes its value to an `RsfStep` icall, plus `sites.json` (site → IL offset → decompiled C#
   line). Reused only for the same fn, overload, depth, build, input vector (its hash) and rsre source;
   `--dry` stops here. A failed pick fails the run and leaves no input behind; ours' steps must
   come from the picked vector (`src`). `tools/stepdiff-test.sh` checks this on two vectors.
2. `mono-oracle steppick`: the input vector → `<dir>/input/<fn>.jsonl`.
3. Ours: the port's crate's vectors test on that one vector, built with `RSF_TRACE_LOCALS=<fn>`.
   `#[hit]`, `#[port]` and `#[cover]` expand the named fns through `#[trace_locals]`; the env
   change rebuilds that crate once. Its steps go to `<dir>/ours.jsonl` (`RSF_STEP_OUT`).
   No build for an rsf-server fn with the default `--trace` and no `--fresh`: when a recent master's
   `out/bin/<master>/vectors-traced` (built `RSF_TRACE_LOCALS='*'` by each wave, tools/bin-archive-traced.sh)
   has the fn's file as HEAD has it (tools/traced-at.sh), that binary runs and tools/step-filter.py keeps
   the fn's own steps. A change elsewhere that the fn calls isn't in that binary: `--fresh` builds.
4. `mono-oracle stepdiff`: the vector through Mono on the overlay (`RSF_MONO_MANAGED`), aligned
   against ours, reported.

`out/stepdiff/` holds Facepunch code (the overlay) and its decompiled lines: it never goes in a
tracked file, commit, fixture or doc. The terminal report quotes the C# line; that's local.

A port with no `#[hit]`/`#[port]`/`#[cover]` (some engine-free crates) isn't traced: put
`#[rsf_port::trace_locals]` on it for the session.

## Alignment

Values are compared per variable, as exact bytes (floats by bits; Vector3/Quaternion as their
f32 words). Each vanilla variable (a local, field or `return`, per method) pairs with one of
ours, first match wins, in three passes:

1. **name**: `estimatedSpeed`, `<estimatedSpeed>k__BackingField` and `self.estimated_speed`
   normalise alike;
2. **value**: same first assigned value;
3. **order**: the next unpaired variable of the same width, in order of first assignment.

Then vanilla's steps are walked in order; the n-th assignment of a vanilla variable is compared
with the n-th of its pair. The report says which pass paired the differing variable: an `order`
pairing on a Rust temporary vanilla doesn't have can point at the wrong line, so read the 3 steps
before it. Variables left unpaired on either side are listed, not compared; the `no difference`
line ends with the count and names of unpaired vanilla stores. Rust's shadowed `let`s with one name
count as one variable, as does C#'s reused local slot.

A field vanilla stores but ours computes on read (`estimatedSpeed2D`) has no ours store to pair
with. Put `#[rsf_port::trace_locals(ret = "estimatedSpeed2D")]` on ours' getter for the session:
its result is logged under that name and pairs by name, provided the port calls the getter during
the vector's check.

`SKIPPED` (exit 1): no value was compared. Ours' check skipped the vector (the reason is printed:
usually a `pre` field with no setter, which names the setter to add, or a parameter type with no
`FromProbe`), either side logged no step, or no variable paired.

A panic on ours (its check's outcome is in ours.jsonl) is reported at the first vanilla store past
ours' last traced step: the line ours died on, or the one after it.

## Proof

stepdiff is a diagnostic: use it when a fn-level divergence has a runnable vector, and never block a
push on it. A push's proof is the targeted A/B plus the det gate; the wave does the rest
(FIX-AGENT-BRIEF.md § Loop).

When a stepdiff is quoted, a `no difference` counts only when both sides ran and the fixed value is
paired: if it is among the unpaired vanilla stores, it was never compared. A `SKIPPED` proves nothing.

- **FlameTurret.MovementUpdate, f32::clamp**: § Worked example.
- **BasePlayer.UpdateEstimatedVelocity** (passive-gather `r2#371247`, a moving player): no
  difference, 4 steps each; estimatedSpeed2D vanilla only (ours computes it on read).
- **PlayerMetabolism.RunMetabolism, the heal f32-in-f64** (fix-heal): not reproduced. No vector
  of it exists, and a DoMetabolismDamage vector relabelled as one throws in the oracle
  (GetMaxCalories, its MetabolismAttributes unset). Needs a captured RunMetabolism vector.

## Worked example

fix-flameclamp's bug, from its pre-fix code: vfuzz found that a plugin-set negative `arc` crashes
ours' FlameTurret sweep. Input: `data/vectors/FlameTurret.MovementUpdate.jsonl`'s first vector
with the turret's `arc` set to `0xc2340000` (-45), saved under out/. rsf-deploy's ports carry no
`#[hit]`, so `#[rsf_port::trace_locals]` went on `movement_update` for the run.

```sh
task stepdiff -- FlameTurret.MovementUpdate --input out/<you>/FlameTurret.MovementUpdate.jsonl
```

The report: `ours panicked at vanilla step 5 of 5 (Vector3.y)`. That is vanilla's store at
FlameTurret.MovementUpdate's C# line 11 (Mathf.Clamp to ±arc, = -45; Mathf.Clamp only compares, so
min > max is no error). The three steps before it are equal on both sides (lastMovementUpdate, aimDir,
turnDir), and ours' last is flame.rs:139: the next line, `f32::clamp`, panics on min > max. Fix:
`rsf_unity::mathf::clamp`, then `tools/mono-oracle vfuzz` as its Oracle-Proof.
