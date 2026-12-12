# Autoprobe handover (paused 2026-12-12)

Generated vector probes for fns no hand-written probe names, and their capture. Paused for the porting-workflow
redesign; the all-chunks capture was never started.

## What exists

- data/vector-probes/server/auto-*.toml: 42 files, 5483 probes, 3.0 MB. emit-ready 417 and emit-near 406 (fix-emit's
  near.tsv); the other 4660 are vector-queue bucket c, of which 306 are hot (>2M census calls; `-hot` files, cap 1,
  max 8). Others: cap 4, max 24. 3240 carry the `--wide` superset.
- Left out: 69 fns rsre can't packet (explicit interface impls such as `X.Facepunch.Pool.IPooled.LeavePool`, fields
  or properties named as methods; out/autoprobe/packet-failed.txt), 18 iterator/async fns (state machines).
- Vectors installed: data/vectors/server/auto-emit-ready (39 fns: 128 pass, 16 known fails),
  auto-emit-near (5 fns: 11 pass, 2 known). Every vector, skip-only included (most are "not ported": emit
  candidates), is in out/autoprobe/vec-er (238 fns, 31 MB) and vec-near (322 fns, 54 MB) for fix-emit.
- 179 emit-ready and 84 emit-near fns have no vectors. Every one of the 179 is called in the census;
  out/autoprobe/er-uncalled-by-system.tsv groups them.

## Tools

- tools/autoprobe.sh (`ONLY=<groups>` regenerates just those; reads queue.tsv columns by header). Each chunk is
  `replay probes-gen --vectors --wide`; regenerate one file with tools/probes-regen.sh <file>.
- `--wide` (tools/replay/src/probes_vectors_wide.rs): when rsre cut a closure (a `frontier` or `shared` stop, nearly
  every fn), the probe adds `@BaseEntity` (+ `@<this>` for a part), `rng` and `invokes`.
- tools/packets-ensure.sh: missing rsre packets, a failing batch halved. Needs tools/rsre/bin (`task rsre:build`).
- tools/autoprobe-check.py <toml>: generated vs hand probes. 16 hand fns: of 51 fields vanilla wrote, 29 by name,
  +12 via save, +4 via `@BaseEntity`; the 6 left (held engineController.FuelSystem, AIBrainSenses Memory) are now
  data/vector-probes/server/include.txt lines.
- tools/autoprobe-arm.py OUT PROBES… --have <vec dir>… --first <Types>: one arm file, every probe with no vectors yet.
- tools/census-run.sh: `PROBES=` (armed in window 0, after load), `MAX_MB=` (stop before a window past it).

## Next capture (not run)

```
python3 tools/autoprobe-arm.py out/autoprobe/arm-all.toml data/vector-probes/server/auto-*.toml \
  --have out/autoprobe/vec-er --have out/autoprobe/vec-near \
  --first Climate,SpawnGroup,BuildingBlock,TerrainMeta,Construction,PuzzleReset,ServerOcclusion,SpawnHandler,MagnetCrane,Workbench,BaseMountable,BaseNavigator,BaseAIBrain,ItemDefinition,BaseNetworkable,Buoyancy,NPCPlayer,AIInformationZone,BaseOven,EntityFlag_Toggle,PlanterBox,OrnateFrame,RHIB
SERVER_DIR=/srv/agents/work/rust-builds/26139947-autoprobe PORT=29380 MINUTES=200 CENSUS=0 CENSUS_RUN=autoprobe-all \
  MAX_MB=8192 PROBES=$PWD/out/autoprobe/arm-all.toml tools/locked.sh vanilla tools/census-run.sh   # background
cat $(ls -v out/botfarm/autoprobe-all/r*/probe.jsonl) > out/autoprobe/all.jsonl
target/sim/vectors out/autoprobe/all.jsonl --out out/autoprobe/vec-all --cap 24 --per-shape 2
RSF_VECTORS_DIR=$PWD/out/autoprobe/vec-all RSF_VECTORS_STATUS=out/autoprobe/vec-all-status.json \
  tools/locked.sh build nice -n 10 cargo test --profile sim -p rsf-server --test vectors -j 4 -- --nocapture
```
Then install only the fns with a pass or fail into data/vectors/server/auto-<x>/ with a known.txt (PASSIVE-CAPTURE.md § Loop 5).
The `--first` list is research/state-port-queue.md (fields-statequeue): ranks 11–23 plus its named candidates. Its
ranks 31–60 aren't in that file. All probes arm in one `rsf.probes`, so `--first` orders patching only; when a run
is cut short, the script order (census-run.sh `list`) decides coverage.

## Sizes and times measured

- Arming: 417 probes in about 1 min. Expect about 12 min for about 5k (passive: 173 s per 1302).
- emit-ready, 100 min: 10 of 19 scripts (windows 260–1370 s), tap wrote 174 MB. emit-near, 200 min: 61 windows,
  397 MB. Both armed once, so a fn's `max` holds for the whole session: window r1 records most fns.
- Expect 2–4 GB raw for all chunks, more with the hot files. MAX_MB=8192 stops the run.

## Gotchas

- vecfirst's queue.tsv gained a `class` column on 2026-12-12: read its columns by header.
- rsre folds a coroutine's `<Name>d__#` into the fn's packet: detect state machines from
  out/decomp/26139947/index.json types.
- A `.c??` chunk glob or `auto-$g-*` rm also matches `$g-hot`: autoprobe.sh deletes `auto-$g-[0-9]*`.
- Never read a script's own output file (a sed appending to its input ran 2.5 h and took ~110 GB).
- Clone /srv/agents/work/rust-builds/26139947-autoprobe (6.4 GB reflink) is still there; delete it if the line ends.
