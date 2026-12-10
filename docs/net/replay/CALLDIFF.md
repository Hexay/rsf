# replay calldiff — the first call where ours and vanilla part

Part of docs/net/REPLAY.md § Which tool. Code: `tools/calldiff` (engine-free crate, its own bin),
`tools/replay/src/calldiff/` (entry/run-dir resolution, `gen`).

## Use

```sh
# 1. a probe file arming the port-tagged fns of the area (globs over ours' ledger), with frame stamps
target/sim/replay calldiff gen --fns 'BasePlayer.*,PlayerInventory.*,Item.*,ItemContainer.*' --out out/<you>/cd.toml
# 2. vanilla window with those probes (re-arm per run: the window byte cap counts from the last arm)
BOTFARM_REPRO_RUN=<you> tools/locked.sh vanilla target/sim/botfarm repro run <script> --probes out/<you>/cd.toml
#    the repro's replay of the window passes `+rsf.trace` of the same file (it has `frame = true`)
# 3. diff (≈1 s)
target/sim/replay calldiff out/botfarm/<you>/r<n> --user <SteamID> [--from S]
target/sim/calldiff <probe.jsonl> <trace.jsonl> [flags]        # same, no replay build needed
```

`replay calldiff <entry>` diffs out/regress/<entry>/probe.jsonl against its newest own run's
trace.jsonl; `<vanilla dir> <ours dir>` takes any two dirs. Flags: `--user` (only calls on that
player, their callers and callees: start here, the handshake is noise otherwise), `--from S` (pick
from S seconds into the window, e.g. the action's time from the repro print), `--shift 0.15`,
`--context 4`, `--next 5`, `--all`, `--idmap F`, `--json F`, `--build B` (the decompile the
report points into; default the newest under out/decomp). Exit 0 when nothing differs.

## What it prints

The first divergent call: MISSING on ours / EXTRA on ours / UNEQUAL (fields), its probed caller
path on that side, and ±context calls of the frame marked `=` paired, `≠` paired unequal, `-`
vanilla only, `+` ours only. Then its fn's sites: ours' `/// port:` (and `/// inlines:`) lines as
`file:line` under crates/, and vanilla's declaration in `out/decomp/<build>/src/<asm>/[<ns>/]<Type>.cs:line`
(first overload; `--json` carries both as `port_sites`, `decomp`). Then the frame's other divergences, the next frames' firsts, the first
moved call and the first reorder. Above: fns vanilla calls that ours' trace never armed
(unported), fields one side always records null (vanilla's non-simple returns), structural fns.

## Hand-off to stepdiff

Below the sites: when vanilla's record of the divergent call carries `pre` (its fn armed as a
vector probe, PROBES.md § Vectors), a ready line `task stepdiff -- <Type.Method> --input
<abs probe.jsonl>#<seq>` (statement-level vanilla vs ours from that one record); else the
`data/vector-probes/server/<system>.toml` to re-run the window with. Every pick also writes
`calldiff.first.json` beside ours' trace: fn, kind, frame, seq, `this`, args, both rets, ours'
args, caller path and `input` (stepdiff's `<probe>#<seq>`, null without `pre`).

## How it aligns

- Frames: vanilla's are its `frameCount`, keyed by the frame's start `Time.time` from rand.jsonl's
  SaveClockTap `frames` runs; ours' steps (`vt`) fold onto the latest vanilla frame begun.
- Calls pair by (fn, `this` through idmap.json) under the same caller fn, then anywhere in the frame,
  then by fn alone. Ours' `#[hit]` `ent` (the first `Entity` param, `loose`) is not a `this`.
- Not divergences: a missing call with an extra twin within `--shift` s (moved; ours handles packets
  on its own step grid), order within a frame (reorders, reported), a missing/extra call whose
  callees all paired (a wrapper the other side tags differently), nested same-tag partial ports
  (merged), fns vanilla calls in ≥90% of frames (counts; values still compared), structural fns
  (parting in ≥10 frames and half of those calling them) and fns ours never calls (listed).
- A call differing only in `ret` gives way to the first divergence nested in it (its cause).
- `--user U`: calls on U's SteamID or entities. Ours' `#[hit]` records carry no `user`, so ours
  takes vanilla's entities for U, mapped through idmap.json.

## Inlined callees

Where ours does a vanilla callee inside its caller's body instead of calling its tagged fn, tag
the caller `/// inlines: Type.Method[, …]` below its `/// port:` line. `#[hit]` records it,
`+rsf.trace` writes it to trace.fns.json's `inlines`, calldiff drops vanilla's calls of that
callee under that caller (not elsewhere), and `porttags unported`/`progress` count it as ported.
Without the tag, the caller ranks as the first divergence on every run that reaches it.

## Cost

Vanilla ≈8.5 µs per probed call (Harmony prefix/postfix + record). An idle server with ~600
methods armed spends ≈5% of wall in the tap; a busy window several times that. Arm the area's
globs, not everything. Ours: only armed fns build records.

`gen` leaves out reads by default (`Is*`, `Has*`, `Get*`, `Can*`, `Should*`, `Supports*`, `Equal*`,
`To*`, `Find*` methods, unless named exactly): armed, they were 84% of a busy capture's calls
and slowed vanilla's frames ~2.6× (dropmove-eggs-s35: mean dt 4.2 → 11.1 ms), which moves a
wall-clock capture's timing. `--reads` arms them, for det-mode captures (fixed frame step).

calldiff streams both files, so multi-GB det captures fit: pass 1 reads each side whole for frame
keys, fns, always-null fields and `--user`'s entities; pass 2 pairs frame by frame keeping only
tallies (counts, structural rows, strays, the first move and reorder); pass 3 re-reads up to the
pick and `--next` frames past it. Memory is one frame plus the `--shift` window; time is about
2.x reads of the files. Both files must be in frame order (records are written on the main
thread); a side going backwards is an error naming the frame.

Det runs key frames by index (`calldiff/src/det.rs`): ours' trace `f` is the det frame, and its frame 0
also holds ours' whole boot, so det compares from frame 1 (boot rows are det-phases'). Until
2026-12-10 ours was keyed one frame early (`f − 1`); picks from before then name the wrong frame.
