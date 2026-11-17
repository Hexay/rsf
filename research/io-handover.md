# Electricity handover (fix-io14)

Branch `fix-io14` (worktree `/srv/agents/work/rf-io6`) = fix-io13 + master 7f2a350e (merge
c915a0fc, pinned by main as `fix-io14-pin`) + the commits below. IO ports are checked by
`cargo test -p rsf-io --test vectors` (`RSF_IO_VECTORS=<absolute dir>` runs one). IO world check:
`RSF_IO_WORLD=<vanilla server.log> task io:world`. Earlier work: git history of this file.
Docs: docs/server/DEPLOYABLES.md § IO graph, § CCTV, ComputerStation, PagerEntity.

## Done (fix-io14)

1. **`wire` repro verb** (e7ca64dd): `wire <out prefab> <slot> <in prefab> <slot>`
   (`crates/rsf-client/src/bot/script_wire.rs`); `rpcs` takes several strings (`""` = empty,
   Server_SetID needs old + new); replay remaps the ids in RPC_WireStarted / RPC_MakeConnection
   (`tools/replay/src/rewrite.rs`: without it a net-id shift wires the wrong entity in ours).
   Check: `data/repro/cctv-wired.txt` runs r5/r7/r8 — generator→camera and generator→ioEnt
   connections, line points and slack equal vanilla's window.end.sav.
2. **Pager** (ba8fb448): the pager is an item's associated entity, spawned without ServerInit,
   so ours saved frequency 0; statediff prints an all-default submessage as `ioEntity: - | {}`,
   which looked like "vanilla has no ioEntity". `entity/associated.rs` now runs the electric
   ServerInit. The 4 entries are each 1 state diff better (`regress run …`: 143/475/126/277).
3. **ComputerStationIO / generator** (4ef8d20e): the deployed station's power input is its
   `computerstation.ioEnt` child (rsf-io `Kind::Light`, consumption 5, On follows power: it had no
   io node, so a wire to it was refused); `spawnedIo` links in `children::spawn_for` (an unmounted
   station saved `simpleUID {}`); ElectricGenerator.Save writes `electricGenerator` on disk.

## Gate

Goal commits 4ef8d20e: clippy (rsf-client, rsf-server, rsf-io, replay, porttags), porttags lint,
rsf-io tests ok; not gated yet (main: gate once fix-io14-pin is on master). Expect the 4 pager
entries better (ratchet `--update`) and possibly windows with deployed computer stations / new
generators to move (ioEnt node, electricGenerator on disk).

## Open (next)

- CCTV `ServerTick` `Locked` (goal 2): blocked on mounting the deployed station in
  `data/repro/cctv-wired.txt`: `RPC_WantsMount` replies but the bot is not mounted (no
  ReceiveBookmarks), so AddBookmark/BeginControlling do nothing (vanilla and ours agree).
  Likely `CanPlayerSeeMountAnchor` (capsule eyes → mountAnchor + 0.3 up, Deployed layer) from
  where the bot stands; try standing on the anchor side (spawns face the bot's spot at spawn
  time) or a `beside`-style teleport to the anchor. Server_SetID also fails MaxDistance(3) at
  times (camera position from the bot's approach). Port facts: ticks run from `CCTVWorkQueue`;
  `Locked` only while Reserved5 and non-static; IsObstructedByGeometry geometry in git history.
- ComputerStationIO.ShouldDrainBattery (drain only while the station is On): not ported.
- Clan score of the gearbox rotator: `AddClanScore` → ClanManager.AddScore → LocalClan
  AddScoreEvent (SQLite score table); not small, not started.
- Not ported in ComputerStation: `AddRemoteVoiceListeners`, BIG_BROTHER achievement.
- The `wire` verb picks the *nearest* prefab by name: a stale generator from an earlier run gets
  wired (`--reset` keeps entities the bot did not see spawn); `clear 20` at the script's top.
- Gotcha: Edit with an empty new_string that ends a line joins the next line onto it; check the
  diff after deleting debug lines.
- Gotcha: `+rsf.persist <f>` loads `<f>` when it exists; `--target-dir target/alt` binaries need
  `libsteam_api.so` copied from `target/sim/`.

## Install at merge

- No truth changes. Earlier captures: `out/vectors/io-gearbox`, `out/vectors/io11-pg-spawns`,
  `out/vectors/io-powergrid3`.
