# Probes — config file, stacks, size limits

Part of docs/net/PROBES.md (§ references below without a file are there).
`tools/probe-check.sh <probes.toml> <install>` puts a list through the tap's own parser and binder without a server and prints how many
methods it arms. tools/tap-run.sh refuses to boot on a rejected list, and stops a server whose log does not repeat that number.

## Config: `data/probes.toml` (hand-written) / `data/probes.auto.toml` (generated)

```toml
[[probe]]
fn = "Planner.HasLineOfSight"     # Type.Method, as in the decompile (nested types: Outer+Inner)
args = ["deployPos"]              # parameter names to record; omit = all simple-typed params
watch = ["player.eyes.position", "target.ray.origin"]   # member paths off `this`/params; another root = a member of `this` (`currentPopulation`, `name`)
ret = true                        # record the return value
tags = ["Admin.moderatorid"]      # `/// port:` tags naming this fn other than `fn` (ours looks up either)
auto = true                       # generated: only `#[port]` functions record it on ours
cap = 40                          # vanilla: records per second (wall; det runs: det clock, § Caps); 0/absent = no cap
max = 24                          # vanilla: records per arm (§ Caps, passive capture); absent = no limit
when = { ent = [24855], frames = "160-170", args = { amount = 5 } }   # § When
stack = 4                         # record the caller chain (§ Stacks below)
callees = 1                       # / callers = N: arm the chain too (§ Call chains)
frame = true                      # vanilla: stamp `f` (frameCount) and `tt` (Time.time bits); ours: a `+rsf.trace` of this file stamps `f`, `vt` (docs/net/replay/CALLDIFF.md)
```

## Stacks

`stack = N` adds `"stack": [..]`, innermost caller first. Vanilla: managed frames past the patched
fn as `Type.Method` (a patched caller by its original name, generics without arguments, a local
function `<M>g__F|1_0` as `M.F`). Ours: the
`#[hit]`/`#[port]` fns in flight (port tags = vanilla names; unported frames are absent), kept on a
thread-local only while some armed spec has `stack` (off: one relaxed load per fn).

## Size limits

`RSF_PROBE_MAX_MB` (default 1024) caps one window: the bytes since boot or the last `rsf.probes`
re-arm, so a warm repro vanilla probes every new window afresh (big graphs over a long scenario need
more: farming ≈ 3000). `RSF_PROBE_HARD_MB` (default 8192, never below the window cap) caps
probe.jsonl over the whole process, for disk safety. A record over either is dropped
(`probe-done.json`: `dropped`, `bytes` = the process's, `window_bytes` = this window's). Code:
`tools/tap/src/ProbeTapOut.cs`.
