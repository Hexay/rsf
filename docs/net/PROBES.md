# Probes — function-level records from vanilla and from ours

A probe records one call of a named function: its inputs, chosen state, and result. Vanilla's come
from the tap mod (Harmony, `tools/tap/src/Probe*.cs`); ours from rsf-server at the matching
`/// port: Type.Method` function. The replay aligns the two streams per action and reports the
first function whose record differs — where in the code we diverge, with the values.

## Config: `data/probes.toml` (checked in; both sides read it)

```toml
[[probe]]
fn = "Planner.HasLineOfSight"     # Type.Method, as in `/// port:` and the decompile
args = ["deployPos"]              # parameter names to record; omit = all simple-typed params
watch = ["player.eyes.position", "target.ray.origin"]   # member paths off `this`/params
ret = true                        # record the return value
```

`+rsf.probes data/probes.toml` (ours) / `RSF_PROBES=<file>` (tap mod) enable them; no config = off,
zero cost.

## Record: one JSON object per line, `probe.jsonl` (beside `tap.jsonl` / in the replay `--out`)

```json
{"t":1793716676.079,"seq":17,"fn":"Planner.HasLineOfSight","depth":0,"ent":24855,"user":76561190000000000,
 "v":{"deployPos":[1,2,3],"player.eyes.position":[1,2,3],"ret":false}}
```

- `t`: unix seconds at entry (vanilla wall clock, same clock as `tap.jsonl`); ours: the replay's mapped time.
- `seq`: per-stream call counter, taken at entry; `depth`: nesting of probed calls (a probed fn
  inside another; outermost 0). A record is written at exit, so nested records precede their parent's.
- `ent`: net id of `this` when it is a networkable, else null; `user`: SteamID of the first
  BasePlayer-typed param, else of `this` when it is a player, else null.
- Timing: `args` and `watch` are read **before** the call, `ret` after it (absent for void fns or
  `ret = false`; null when the fn threw). Main thread only.
- Names: a path's first segment is a param name or `this` (`this.aimDir`); the rest are fields or
  properties. All overloads of `fn` are probed; a name an overload lacks records null.
  `args = []` records no params.
- `v`: name → value. Values: bool, int, string, f32 → **its bits as a u32 hex string `"0x3f800000"`**
  (bit-exact, no decimal round-trip), Vector3/Quaternion → array of those, entity → net id, null.
  A path that throws or is null → null.

## Comparing

Records pair by (`fn`, `user`, `ent`, occurrence order within the replay action's window).
Equal = identical `v` (bits). The replay report prints, per diverging action, the first unequal pair:
fn, field, vanilla value, ours, as floats and bits.

## Ours and the replay

- rsf-server: `crates/rsf-server/src/probe/` (API and cost in its module doc). Ours writes
  `probe.jsonl` beside `+rsf.capture` (the replay's `--out`), else in the cwd; `t` = the sim's
  epoch plus sim time, the clock of our capture.
- replay: vanilla's `probe.jsonl` beside the capture turns probes on (`--probes <toml>`, default
  `data/probes.toml`; `none` = off). Report: a `== probes` totals line and, per action, its first
  unequal pair; report.json `probes`. Code: `tools/replay/src/probes.rs`, `probe_report.rs`.
- Window: a record goes to the latest-starting action window holding its `t` of the member whose
  `user` it is; `user` null → any member's. Records in no window count as "outside".
- `ent` and entity-valued numbers compare through the replay's id remap (vanilla's id → ours);
  `user` is not remapped (dev auth keeps the SteamIDs).
