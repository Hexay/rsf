# replay — draw, spawn and wire streams
Reference for docs/net/REPLAY.md (read its § Which tool first).

## Draw log (`+rsf.randlog`, `replay randdiff`)

Every `rand::` draw of ours goes to `+rsf.randlog <path>` in rand.jsonl's shape plus `gen`
(`pin`/`sim`/`cursor`), `n`, `call`, `frame`, `at` (caller file:line), `tag` (the scope: a Gen2
animal's net id, a loot container's) and, with
`+rsf.randstack N`, `stack`/`sys` (record format: `crates/rsf-server/src/rand/log.rs`). `regress
run` always writes `last-<pid>/randlog.jsonl` (~1 MB per window).

```
replay randdiff <ours A randlog | dir> <ours B randlog | dir>        # a change vs its baseline
replay randdiff <vanilla rand.jsonl | dir> <ours replay out dir>       # port gaps vs vanilla
```
- **A/B** names the first record where the runs part and, separately, the first unpinned draw
  that differs, with per site how many of B's later unpinned draws start from a state A never
  had. Each site has its own stream, so only sites whose own draws changed should be listed.
  Places compare by site, generator and `at`'s file (a one-line source shift is the same place).
  Use it first when regress entries move after a change: run the entries with the baseline
  binary and the new one, then randdiff the two `last-<pid>` dirs.
- **vs vanilla** uses the replay's `pins.json` `draws` (exactly the calls ours had) and reports per
  recorded site (each vanilla call paired with ours' first draw on its state path; calls of an
  entity vanilla draws for at a site ours draws scoped (a Gen2 animal) that no ours `tag` names
  are skipped at every site and counted) the first call ours never opened (`Missing`), drew less of (`Incomplete`), drew
  > `--tol` (0.25 s) off vanilla's time (`Moved`, after the median offset), or ran past (`Extra`);
  plus the unrecorded sites ours draws only unpinned (port gaps where vanilla's draws aren't ours).
- `DoTick/<Type.Method>` sites: InvokeRandomized's ±random jitter of an IOEntity's repeat
  (tools/tap `JitterTap.cs`, NPCAutoTurret left out: ~450 records/s at monuments), tagged by net id;
  ours replays them from `rand::jitter` (IO graph invokes and `entity::invoke_handler`). Player
  turrets' (`AutoTurret.ServerDo`/`SendAimDir`, captures after 2026-12-16; their initial delays:
  site `AutoTurret.ServerInit`, whose stream opens with DecayEntity's `decayVariance` draw, then
  think, do, aim) drive autoturret/replay.rs `arm_timers`: ServerDo on its jittered timer and the
  `ServerThink` grid from its delay (window replays: the save's `invoke_at`). SendAimDir stays on
  the recorded clock ticks. Older captures: ServerDo every frame, grid phased from the recorded tick.

## Spawn stream (`det-spawns.jsonl`, `replay spawndiff`)

Every net id taken, entity spawned and entity killed, beside the randlog: vanilla's from tools/tap
(`RSF_DET_SPAWNS=<last frame>` with determinism-run.sh; `f` = frame, -1 = boot, `what` =
entity / `item:<shortname>` / container, `site` = managed callers; `tools/tap/src/SpawnLog.cs`),
ours' from `+rsf.randlog` (`frame` = sim frame, 0 = boot, `site` = the `NetIds::take` caller;
`determinism/spawnlog.rs`).

```
replay spawndiff <vanilla det-spawns | dir> <ours | dir> [--offset 1] [--frames N] [--json F]
```
Aligns the two id streams (boot and live separately: `+rsf.detids` restarts ours at vanilla's
start uid) by label and names the first missing / extra / out-of-order take, the first after
boot with the next few, where ours' id drift changes, missing/extra counts per label, save
records only one side spawned and kills differing per frame and prefab. Vanilla's boot
map-entity order is normalized by the tap (`SpawnOrder`, sorted by prefab@position); ours spawns
truth `mapentities.<size>.<seed>.json` in that order (`entity/map_entities.rs`); they are never saved
(`DisableSave`), and a window's live save spawns them with ids aside (vanilla made them at its
own boot). Boot also covers modular cars' chassis/`GiveUIDs`/module items
(`vehicle/modular_load.rs`); deep-sea boats' `LootFill` needs truth `lootfill.json`
(`loot/fill.rs`).

**Parent and position** (`spawndiff/lineage.rs`): paired entity takes compare their parent at the
end of the spawn frame (vanilla's parent id through the pairing's id map) and, for roots on both
sides, their position beyond `--pos-tol` (0.01 m; bit-unequal ones within it are counted with max
ulps). Kinds: `unparented in ours`, `parented only in ours`, `other parent` (also what a
same-label spawn order swap looks like), then later reparents. Both logs write
`{"ev":"parent","f"|"frame","id","parent"}` per SetParent of a spawned entity (tap `SetParent`
postfix; ours `spawnlog::parented` from `children::parenting`, `parent::set_parent`,
`farming::parent`). Vanilla's `SetParent` after `Spawn` (NPCSpawner/JunkPileWaterSpawner
`attachToParent`) shows only through these events: on a capture before them (2026-11-18), ours-only
parents are listed as unconfirmed and don't fail the run. Ours reads position at the end of the
frame, vanilla at `Spawn`: NPCs that settle in their spawn frame differ by design.

## First divergence (`replay firstdiv`)

```
replay firstdiv <vanilla dir | ours A dir> <ours dir> [--offset N] [--pos-tol M] [--wire-tol S] [--names F]
```
Every stream both dirs hold, each stream's first divergence by frame, then the earliest with a
few records around it. Mode from the first dir (`firstdiv::mode_of`):
- **det** (`det-rand.jsonl` or `det-spawns.jsonl`, no randlog): frames are vanilla's, ours' =
  vanilla's + `--offset` (1).
- **A/B** (`randlog.jsonl`: two of ours' runs): frames are A's, `--offset` 0.
- **window** (anything else: a botfarm/repro/regress window dir with `rand.jsonl` and/or
  `watch.jsonl`, against the replay's `--out` or a regress `last-<pid>` dir): paired by time,
  frames are ours' sim frames.

Streams (one `firstdiv::STREAMS` entry each; skipped with a note when a side lacks the file):
- spawns: `det-spawns.jsonl` (takes, parent, position, reparent, kills: § Spawn stream); det and
  A/B only.
- draws: det = census against ours' randlog; A/B = `randdiff` A/B; window = `randdiff`'s vanilla
  mode (pinned calls per site via `pins.json`; the earliest Missing/Incomplete/Moved/Extra, its
  frame = ours' at that time, then the next sites' firsts) (§ Draw log).
- watch: both dirs' `watch.jsonl` (STATEDIFF.md § Watch): the first differing entity field (context: its other
  paths that frame, the next entities' firsts) and each static's first differing frame. Windows
  pair as `--by vt` (ours' `vt` on vanilla's `tt`; ours' `tt` can run ~80 ms ahead
  of its `vt`), det/A-B by frame + offset (A/B ids through both idmaps).
- wire: per connection (window: vanilla's conn → ours' from report.json `connections`; A/B: same
  conn id), the server→client messages in send order, vanilla's `tap.jsonl` window slice or A's
  `ours.jsonl` against ours' `ours.jsonl`: the first message whose type differs (order), whose send
  time moved more than `--wire-tol` (0.05 s) against the connection's first-message offset (timing;
  the save_gap preroll is in that offset), or past the shorter list (count); context = ±2 sends,
  both sides. Window and A/B only (`firstdiv_wire.rs`).

Not merged in: probes, invoke registrations. A regress run writes `randlog.jsonl` always and
`watch.jsonl` under `RSF_WATCH`, so `firstdiv out/regress/<entry> out/regress/<entry>/last-<pid>`
names the first draw (and watched value) that parts from vanilla. Code: `firstdiv.rs`,
`spawndiff/first.rs`, `statediff/watch/mod.rs` (`firsts`).

## Actions (`replay actions`)

Each report action carries `vanilla_sent` / `ours_sent`: its response keys in send order, as
`[seconds after the action, key]`, through `align::WINDOW` (1.5 s) past the action's window.
`replay actions` prints them merged by time; a send past the window (it counts for no action)
is marked `>`. Default: differing actions only; `--action` picks one or a range, `--all` every
one. Reports written before 2026-11-21 have no lists: re-run the replay.

## Joins (`replay joins`)

`replay joins <run dir> [--tap F] [--span S]` (run dir = `out/regress/<entry>/last-<pid>`; tap
defaults to its parent's `tap.jsonl`): per player join, vanilla's and ours' (paired by userid and
occurrence) Ready on the pins' clock, FinishLoading sends (one per EnterGame) and the frames
after the Ready that carry Entities / GroupEnter / GroupLeave, each as `+dt[phase ms] eN g+N
g-N FL`. Ours' clock start is server.log's `vanilla clock` line; vanilla's Ready is estimated
from the `enter_games_by_user` pin. Vanilla's stamps are raw wall time: when its phases differ
from the `pinned phase` line while ours' equal it, Time.time lagged during the join (the warp),
not a grid bug (livestock-herd: vanilla handled the Ready 69 ms late). Frames are send gaps over
4 ms, so one long vanilla frame can print as two: siege-wire-s3 user 1's `g-140` / `g-88 g+564`
is one `UpdateSubscriptions` (removes then adds, nothing between, a 20 ms stall mid-loop), and
frames-siege-r2 user 1's `g+464 g-43` / `e916 FL` one 34 ms frame (its `frames` record). `--ids`
lists the entities only one side sent within the span, by prefab, each `id+t gGROUP[layer:x,z]
^parent` (the group its Entities carried). Code: `joins.rs`.

## Groups (`replay groups`)

`replay groups <run dir> [--top N] [--prefab S]`: the entities only one side ever sends (ours' ids
through `idmap.json`), by prefab, each with the group it was last sent in. `--steps <vanilla
conn>,<ours conn>`: that connection's subscription steps paired in order; for each that parts, both
sides' enter order as `group:sent` (the snapshot burst ≤50 ms after the step) and the entities only
one side sent per group. A budgeted `Networkable.UpdateSubscriptions` (adds 100) spends each
group's `networkables.Count`, unsent members (`limitNetworking`) included: a step where ours adds
more groups on equal sends means vanilla counts a member it never sends (proj2-pitchsetter conn 2
step 7: 99 sent on both sides, vanilla stops before 272598257). `--passes`: per user (sessions
merged), the subscription passes (frames of `GroupEnter`/`GroupLeave`) ours vs vanilla's pinned
ones (the run's pins.json; the tap's when it has none) on the pins' clock, matched ±0.02 s, with
each unmatched pass's gap to the other side's nearest (+0.125 = one update late), then vanilla's
`subs` gate reads when the capture has them. Code: `groups.rs`,
`groups_steps.rs`, `groups_passes.rs`.

Vanilla's gate (probes `data/probes-subsplit.toml`, repro `data/repro/sub-farport.txt`
on a `botfarm --save` save): a cell change runs SwitchGroup → OnSubscriptionChange →
high-prio adds (enters only), then the limited pass (remove 200 / add 100, IsReceivingSnapshot
false) 0.008–0.1 s later; removes stop at the group where the summed `networkables.Count` reaches
200 (held-item entities the client never gets count), adds run in the same frame; a hit limit
keeps the flag and the next pass is ≥1.0 s later (1.000/1.123 s on the 8 Hz grid). Pass starts
from sends alone are ambiguous: one pass's emission can pause 15 ms (six players, Entities
snapshots between), while high-prio and its limited pass can be 8 ms apart. Unexplained:
vehicles-gunpairing user 0's 7.458 (L335 E0) then 7.566 (L11 E14) — the gate allows a second
pass within 1 s only while IsReceivingSnapshot, and no 1- or 6-bot repro shows it.

## Order canaries (`+rsf.canary`, `regress run --canary`)

`+rsf.canary archetypes=N,resources=N,entities=N,uidbase=K` shifts what a correct port can't
depend on: throwaway archetypes/resources ahead of the real ones (bevy query order follows
archetype ids), freed entity indices reused in reverse (more than 128 in all: bevy buffers
fewer locally), ours' fresh net ids K later (the replay remaps them). `regress run [names] --canary
<default|spec>` replays each entry normally and under the canary: changed numbers are
`ORDER-DEPENDENT` (fail); same numbers but other `ours.jsonl` bytes or draws are `latent` (pass
with a note). Each names the first differing `ours.jsonl` record and the first draw where the runs
part (site, caller, system; both runs use `+rsf.randstack 8`). `default` =
`archetypes=48,resources=8,entities=512`; run `uidbase=1000` separately (ids then differ by design,
so only numbers and draws are compared). Not part of `task regress`; run it by hand.
