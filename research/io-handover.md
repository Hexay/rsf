# Electricity handover (fix-io13)

Branch `fix-io13` (worktree `/srv/agents/work/rf-io6`), from fix-io12 + master 89eb2c67. Every
port carries `/// port:`; IO ports are checked by `cargo test -p rsf-io --test vectors` (dirs
`data/vectors`, `io-queues`, `io-logic`, `io-devices`, `io-kinetic`, `io-climate`, `io-biofuel`,
`io-powergrid`, `io-gearbox`; `RSF_IO_VECTORS=<absolute dir>` runs one — a relative path silently
runs none). IO world check: `RSF_IO_WORLD=<vanilla server.log> task io:world` (default
out/io-world2); it also compares PackedSyncVar sends (`tests/io_world/sync_check.rs`). Earlier
work: git history of this file. Docs: docs/server/DEPLOYABLES.md § IO graph, § CCTV.

## Done (fix-io13)

1. **GearBox leftovers** (c3d3f291, 0408ec58): rotateProgress / outputtedPower /
   PassthroughItemId sync var sends (`entity/sync_vars.rs` `NetOnly` bytes after the auto-saved
   ones; `io/gearbox.rs`), RefreshCurrentPassthroughItemId every frame, DoRemoves' second
   `OnItemAddedOrRemoved` (`Removal::Restrictor`), lockstep boot phase of
   `TickDestroyPassthroughItem` (`determinism/start.rs`). io-gearbox 4/4 + sync vars 51/51 sends
   identical; io-world2 25/25.
2. **ComputerStation** (f36549e6): `electric/computer.rs`, `computer_rpc.rs`, `cctv_view.rs`,
   `entity/secondary.rs` (SwitchSecondaryGroup → subscriptions). Repro `data/repro/computer.txt`
   (bot verb `rpcs` = one string argument): 0/23 actions differ, all COBALT1-carrying RPCs and
   snapshots paired.
3. ComputerStation `PostServerLoad` gathers in 1 s (vanilla's runs while loading): the replay
   statediff roundtrip test caught an immediate gather.

## Gate

f77daed8 (`out/gate/rf-io6-20261114-022254`): 162/166, all four failures the pager (backed out
since). Gate the head again before merging.

## Open (next)

- CCTV `ServerTick`: only `Locked` on a viewed non-static camera is observable
  (IsObstructedByGeometry: eye = `Eye` (0, 0.0727, 0.179) under CCTV_PITCH, pitch at 0 under
  CCTV_YAW (0.0009, -0.005, 0.0183) under CCTVArm (0, 0.11, 0.221); OverlapSphere r 0.17 at
  eye − 0.1·forward + 0.2 m trace, mask 2162688; serverLerpSpeed 30 via `Mathx.Lerp`). Ticks
  run from `CCTVWorkQueue` on a 0.05 ms realtime budget, so flips are not frame-exact. Blocked on
  a check: a deployed camera must be powered to be viewed, and repro scripts cannot wire power
  (`rsf.call` is scenario-only). Needs a `wire` script verb or a scenario that mounts a player.
- `pager.entity` `ioEntity`: a straight port of PagerEntity.Save (always `genericInt1`, default
  55) made 4 regress entries worse (clocks3-relations, deaths3-prevlives-s3, metab-lifestory-s3,
  sja2-firespread-s35: vanilla absent, ours `{}`), so it was backed out. Find out first why
  vanilla's disk record has no ioEntity there.
- Clan score of the gearbox rotator (`AddClanScore` not ported).
- Not ported in ComputerStation: `AddRemoteVoiceListeners`, BIG_BROTHER achievement.
- Item uid order inside vanilla's frame-288 boat burst (rhib drybox items) and a 3-take event
  one frame late in ours (vanilla f319, ours f320: fuel_storage items) — not IO.
- Not live-checked: catchers and rentable shops on the grid (m2 has none; needs the bigmap).
- Gotcha: `+rsf.persist <f>` loads `<f>` when it exists — delete it before each world-check run.
- Gotcha: binaries built with `--target-dir target/alt` need `libsteam_api.so` copied from
  `target/sim/` (exit 127 otherwise).

## Install at merge

- New vanilla captures (world-check references): `out/vectors/io-gearbox` (fix-io12),
  `out/vectors/io11-pg-spawns`, `out/vectors/io-powergrid3` (fix-io11). No truth changes.
