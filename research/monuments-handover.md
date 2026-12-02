# monuments handover

Task (main): installed truth monuments.json is a by-root merge of worlds 1000/12345 (8) + 2000/2026 (30 of 41);
list-order readers must read the loaded world's own list; world::monuments' by-root lookup keeps monuments.json.

## Change (fix-monuments)
- tools/truth MonumentDump also writes `monuments.<size>.<seed>.json` (same records, one world, list order).
- events/heli/data.rs `install`: HeliData.monuments from `monuments.<WorldInfo.size>.<seed>.json`; no WorldInfo
  or no file → none. HeliData.monuments feeds heli places (destinations, crash sites) and ch47 path.
- Plugin host: rsf-server passes `rsf.world` = `<size>.<seed>` (plugins::start); Driver loads truth after the
  loop; RsfHost/Monuments.cs reads `monuments.<world>.json` (none without it).
- Consumers of monuments.json grepped: heli/data.rs, world/monuments.rs (by root, unchanged), RsfHost/Monuments.cs.

## Vanilla
- PatrolHelicopterAI.cs:1208/1236/1618 iterate TerrainMeta.Path.Monuments; :1649
  `Monuments[Random.Range(0, Monuments.Count)]` (index + count move bytes).
- CH47PathFinder.cs:13-16 iterates TerrainMeta.Path.Monuments in list order.

## Staged truth
- out/truth-stage/truth-extract/mon.1000.12345/monuments.1000.12345.json (8),
  out/truth-stage/truth-extract/mon.2000.2026/monuments.2000.2026.json (41); both equal monumenttags' lists
  (two separate boots: deterministic).
- Trial truth for the A/B: out/truth-stage/monuments/26139947 (out/truth reflink + the two files).
- Install after the pin lands: the two new files only (monuments.json untouched).

## Results
- Full byte A/B, A = replay-at a46e44939 (merge base), B = this branch, both on the trial truth
  (`RSF_REGRESS_TRUTH`): 232/232 same, 0 DIFF, 0 ERROR; regress 232 PASS both sides (out/monuments/ab1/).
  No regress window draws a heli destination or CH47 path from the list, so no byte moves today; the fix
  matters for live servers and future heli/CH47 entries.
- Vectors: the bench (src/vector/mod.rs, map 1000/12345) now reads monuments.1000.12345.json. Without it
  installed, 12 PatrolHelicopterAI vectors fail (destination: no monuments); with `RSF_VECTORS_TRUTH` = the trial
  truth, PatrolHelicopterAI 329 pass / 4 known / 0 fail. The heli vectors were captured on 1000/12345:
  vanilla's destination (835.1, 118.0, -435.8) is oilrig_1 of that world's 8. Install the two files in the
  same wave as this branch, or the gate's vector stage fails. Prepush ran with RSF_VECTORS_TRUTH = the trial truth.
- Plugin host builds (private STANDIN/PLUGINHOST under out/monuments/); main's wave rebuilds it (--host).
