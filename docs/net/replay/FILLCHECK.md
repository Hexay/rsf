# Fill check

Every vanilla `DensitySpawnPopulation.SubFill` try of one det run, re-run through ours' fill functions in
one boot. It lists every spawn-placement mismatch at once, so hunts don't find them one sample at a time.
Use it before a traced-boot hunt on a SubFill draw divergence (`|` spans in samplediff).

## Capture (vanilla)

`RSF_TAP_FILL=1` arms tools/tap `FillTap` in a det recording and writes `det-fill.jsonl` (its schema is in the
class doc). To capture an existing entry, replay its recorded input:

    OUT=out/det/scen/fillcap-<name> SCENARIO=data/det/base.scenario.txt INPUT=out/regress/det-<name>/det-input.bin \
      HOLDERS=<bots> FRAMES=<past the fill> TAP_BIN=out/tap-bin/fill-tap CLIENT=<rsf-client> RSF_TAP_FILL=1 \
      tools/locked.sh vanilla tools/det-record.sh

Check that its `det-rand.jsonl` equals the entry's up to the fill frame (the tap draws nothing).

## Check (ours)

    tools/fillcheck.sh out/regress/det-<name> out/det/scen/fillcap-<name>/det-fill.jsonl [FRAMES] [server args]

This is a det run with `+rsf.fillcheck <det-fill.jsonl>,<out.tsv>`. It pairs ours' SubFill calls with vanilla's
(same population, frame ±2). At ours' k-th sample it feeds vanilla's k-th sample's tries (x, z) to
`SpawnDistribution::try_once`, and an ok sample's position to `Population::post_sample`. So the world holds ours'
spawns so far: the same as vanilla's until the first real mismatch.

`out/fillcheck/<entry>.tsv` holds one row per mismatch:
`f  sub#  pop  sample  try  kind  vanilla  ours  detail`.
`.groups.tsv` counts the rows by cause, with each cause's first row.

| kind | meaning |
| --- | --- |
| `height`, `factor` | terrain height or spawn filter factor differs (map data or the port) |
| `cast` | placement ray: vanilla's hit (y@layer) vs ours'; detail is vanilla's collider path, prefab and net id |
| `sphere` | radius-check sphere result |
| `outcome` | `try_once`'s class differs with every query equal (port logic) |
| `filterradius`, `npc`, `shore` | one post-sample filter's reject, compared on its own wherever vanilla recorded it (FilterRadius needs a capture with `fr` lines) |
| `filter` | the filter chain's verdict differs and no single filter row explains it (TutorialIsland, Monument) |
| `count` | density count at the position |
| `spawn` | `TrySpawn`'s result (`SpawnHandler.Validate` checks and bounds); detail is vanilla's x z |
| `sub`, `samples` | a SubFill or sample count only one side made |

A `~` kind (`~factor`, `~cast`) is a value that moved without changing the try's outcome. Those groups sort
last: float drift draws nothing different. A cast row's detail names both sides' hit prefab, then (after `; ids`)
the net ids. Its group is keyed by vanilla's collider path and both prefabs.

## Every capture

`data/det/fillcaps.txt` lists the captures (`<name> <entry> <capture dir> [server args]`).
`tools/fillcheck-all.sh [name…]` checks each one on the checkout's built replay and prints one line per
capture: outcome-changing rows and drift rows. It exits 1 on any outcome-changing row. The coordinator's
re-pin wave runs it on the re-pinned binary. A new capture is recorded once per entry and kept under
`out/det/scen/fillcap-<name>`.

A `cast` group on one collider path is a collider ours has (or lacks) that vanilla's doesn't, such as a runtime
collider toggle (research/collider-toggles.md).
