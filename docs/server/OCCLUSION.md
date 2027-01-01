# Server occlusion (`occlusion/`)

Vanilla's `ServerOcclusion` (on by default): two players far apart whose line of sight over a
2 m voxel grid is blocked are not networked to each other — no snapshots, no positions; a player
lost from sight is `EntityDestroy`ed on the other's client, one seen again is re-sent.
Vanilla: `ServerOcclusion.cs`, `ServerOcclusionJobs/`, `BasePlayer.cs:13907-14610`,
`BaseNetworkable.cs:1004-1284`.

## The grid (`grid.rs`)

- 16 m chunks × 8³ sub-grid cells of 2 m; y spans −100..+100 (`MaxY` 200). A 1000 m map is
  63×13×63 chunks, 500×100×500 cells. Cell of a point: `RoundToInt(p/2 + axis/2)` per axis
  (banker's rounding; axis = size/2, 100 for y); cell (0,0,0) means "outside" (`default(SubGrid)`).
- A cell is blocked when both samples (centre, centre + 1 m) are inside terrain
  (`AntiHack.TestInsideTerrain`) or inside a World-layer mesh tagged `AllowBarricadePlacement`
  (rocks, cliffs: `AreInsideMesh`). Only chunks whose box (or the box above) overlaps the terrain
  collider carry bits (broad phase), so deep underground is *open*.
- File `<map>_occlusion_3.dat` (`WriteGridToFile`): `i32 chunkCount, bool includeRocks`, then per
  chunk `i32 bitLength` (0 or 512) and `bitLength/8` bytes, bits little-endian.
- **We read vanilla's file; we do not generate it.** Generation needs PhysX box-vs-heightfield
  overlaps, backface ray hits on World meshes and the `AllowBarricadePlacement` tag, which
  colliders.bin does not carry. `tools/map-sav.sh` boots vanilla on the map and copies the grid it
  writes to `out/occlusion/<build>/` (`OCC=`) (gitignored; never commit it). The 1000/12345 grid has 2,594,122
  blocked cells in 8,659 chunks.
- `rsf.occlusion <path|none>`: default `out/occlusion/26139947/<map stem>_occlusion_3.dat`. A
  missing or bad file warns and leaves nothing blocked (occlusion still runs: every pair passes).

## Line of sight (`trace.rs`)

`Algorithm.Trace`: 3D Bresenham from one cell to the other (the target cell is not tested). A
blocked cell still passes when one of four neighbour triples is fully open
(`NeighbourBlockedThreeAxis`; the step signs are never 0, so the one/two-axis variants are dead).
More than `antihack.server_occlusion_blocked_grid_threshold` (0) failing cells = blocked.
Results are cached by unordered cell-index pair, first direction wins, FIFO 32768
(`OcclusionCache`). Gotcha: `GridDefinition.GetGridIndex` multiplies y by the *z* chunk count
(same as x on square maps; ported as is).

## The pass (`pairs.rs`, `send.rs`)

Runs every frame before `send_network_positions`, and in the Network schedule between
`update_subscriptions` and `send_snapshot_queue` (vanilla: FinalizeTickParallel's occlusion pass
sits between UpdateSubscriptions and ConnectedPlayersUpdate's queue flush).

1. Connected players' cells from eyes (position + 1.5 m). Sleepers keep their last connected cell;
   one loaded asleep takes its position's (`SetupGrid`).
2. Per connected observer, every other player (sleepers too) in a group it subscribes to.
   `lastPlayerVisibility` entries for players who leave that view are dropped
   (`OcclusionLeavePlayersGroup`), but a disconnect keeps them: on rejoin they are still "seen". Status: seen < 2 s ago (`OcclusionPollRate`) → visible, untested;
   a connected player closer than 25 cells Manhattan (`MinOcclusionDistance`, ≈50 m), either one
   outside the grid, or an observer with `disable_los` / `admin_bypass`+admin → found untested;
   a sleeper → traced (always, even when close; `disable_sleeper_los` skips); else traced.
3. Found: frame cache (from, to) + `unoccludedSubscribers`; `lastPlayerVisibility = now`; never seen
   before → snapshot of the player then each child it `ShouldNetworkTo`. Lost and seen before
   (expired) → forgotten, `EntityDestroy` of every child (seen or not), then the player. Both go
   through `children` in add order, held or not (a phone's mobile inventory, a parented entity).

`ShouldNetworkTo` (`entity::save::should_network_to` → `occlusion::network_to`): a player, and
every child that inherits its network group (held or not, a child's own too), reaches another occlusion-supporting player only if the frame cache
has the pair. Positions (`send_network_positions`) go to the player's `unoccludedSubscribers`;
`SendNetworkUpdate_Position` filters by `ShouldNetworkTo`. Bots (`userID < 10000000`, the unit
tests' 11/22) never take part (`SupportsServerOcclusion`).

## Settings

`rsf.serverocclusion` (true; vanilla's `-disable-server-occlusion`), `rsf.occlusion`,
`antihack.server_occlusion_{admin_bypass,blocked_grid_threshold,neighbour_threshold,
use_neighbour_thresholds,caching,disable_los,disable_sleeper_los,save_grid}` with vanilla's
defaults (`save_grid` accepted, unused).

Not ported: spectators' group (`SpectatorSubStrategy`), computer-station and deep-sea observer
skips, `isInvisible`, transfer protection, relationship-manager occlusion
(`allowRelationshipServerOcclusion`), the debug commands (`serverocclusiondebug`,
`OcclusionValidateGroups`).

Botfarm residue (`destroy player` still differing): a destroy one action early or late (the 2 s
poll phase follows our `lastPlayerVisibility` times, not vanilla's) and pairs whose positions
already diverged (AntiHack, combat); the children a destroy lists follow our inventory state.
`rsf_server::occlusion::send` logs each hide at debug (`player X hidden from Y`).

Tests: `occlusion::trace::tests`, `tests::occlusion` (wall → destroy children then player after the
poll rate, hidden positions, re-sent when clear; children that aren't held, in order; close pairs never traced; disabled; vanilla file
reads when present).
