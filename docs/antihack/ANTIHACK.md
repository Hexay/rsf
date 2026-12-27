# rsf-antihack — vanilla movement AntiHack

M2 workstream W4: vanilla's movement checks ported over `rsf-physics` as a pure
library, verified against vanilla with a fuzz/replay oracle (acacia's physics loop:
`C:\Users\Hexay\acacia\acacia\docs\testing.md` §"Movement physics").

## Ported checks (build 25902425 = staging 25675327 for every ported method; `rsre diff` is empty)

| Check | Vanilla | Port | Convars (defaults, verified live) |
|---|---|---|---|
| Tick distance | `BasePlayer.UpdatePositionFromTick` :15601 | `receive.rs` | `tick_max_distance 1.1`, `_falling 4` (in air / 1 s after), `_parented 3`, `tick_distance_forgiveness 5` |
| Noclip | `AntiHack.AreNoClipping` :1232, `GatherNoClipBatchesJob`, `TestAreNoClipping` :332, `IsColliderBlocking` :280, `TestNoClipping` :233 | `noclip.rs` | `noclip_protection 3` (curve), `noclip_margin 0.16` (r 0.34 at feet+0.6), `noclip_backtracking 0.01`, `noclip_stepsize 0.1`, `noclip_maxsteps 15`, `noclip_reject true`, `noclip_penalty 0` |
| Speed | `AntiHack.AreSpeeding` :1310 + `CalculateRDCs`/`CalcSpeedHackSpeed`/`CalcDistAndBudget`/`TestAreSpeeding` jobs | `speed.rs` | `speedhack_protection 3`, `_forgiveness 2`, `_forgiveness_inertia 10`, `_slopespeed 10` (dead, below), `_water_threshold 0.4`, `_reject true`, `_penalty 0`; walk 2.8 / sprint 5.5 / duck 1.7 / crawl 0.72 m/s |
| Fly | `AntiHack.AreFlying` :1446, `TestAreFlying` :1496, `GatherFlyingBatches`/`DetermineInAir`/`CacheInAirState`/`TestAreFlying` jobs; rejection + rewind `ValidateMoves` :872-911 | `fly.rs`, `validate.rs` | `flyhack_protection 3`, `_extrusion 2`, `_margin 0.1`, `_forgiveness_vertical 1` (+jump 1.5), `_vertical_inertia 7`, `_horizontal 1.5` (+5), `_horizontal_inertia 10`, `_stepsize 0.1`, `_maxsteps 15`, `_reject true`, `_penalty 100` × path length |
| Tick overflow | `ValidateMoves` :919 | `validate.rs` | `tick_buffer_preventions true`, `_reject_threshold 3`, `_noclip_threshold 2` (× `tickrate_cl 32`), `_server_lag_threshold 0.3`, `maxdeltatime 1` |
| Inside terrain | `ValidateAgainstTerrain` :954, `TestInsideTerrain` :1019 | `terrain.rs` | `terrain_protection 1`, `terrain_timeslice 64`, `terrain_padding 0.3`, `terrain_penalty 100`, `terrain_kill true`, `terrain_check_geometry false` |
| Exemptions (26139947) | `AntiHack.ShouldIgnore` :602, `BasePlayer.UsedAdminCheat` :4362 | `ignore.rs` (`Subject` in `TickInput`/`MoveContext`) | `userlevel 2`, `admincheat true`: an admin/developer is ignored within 2 s of `LastAdminCheatTime`, stamped while `modelState.flying` (noclip) and once on the first call; spectators always |
| Violations | `AddViolation` :1780, `FadeViolations` :1701, `EnforceViolations` :1710, `ServerFinalizePlayers` :15964 | `state.rs`, `validate.rs` | `maxviolation 100`, `relaxationrate 0.1`, `relaxationpause 10`, `enforcementlevel 1` (kick), `forceposition true` |

Every ported fn carries `/// port: Type.Method`. `Config` holds the movement convars;
`ah-replay convars <trace>` diffs a live server's values (the oracle tap dumps them) against it.

Vanilla behaviour worth knowing (all reproduced):

- The terrain check runs on frames `frameCount % terrain_timeslice == netId % terrain_timeslice`
  (every 64 frames, 250–330 ms on a loaded botfarm server). Ours' frame count and net ids are not
  vanilla's, so a window replay checks each player when vanilla did (`rsf.pins`
  `clock_ticks.terrain_checks`, `clocks::terrain_check_due`): ClockTap's `terrain` records, else
  fitted from the probed `TestInsideTerrain`/`ShouldIgnore`/`AddViolation` calls (tools/replay
  `terrain_gate_fit.rs`, an estimate) plus each connection's first check when it was ignored
  (`terrain_gate.rs`; it starts an admin's 2 s), else ours' own phase. Live play keeps ours' own phase.
- A finalize runs noclip → speed → fly → tick overflow; the first failing check takes the player out
  of the pipeline. With `*_reject false` the result is `Same` (no move, no force), not `Valid`.
- An Invalid finalize forces the client back with `ForcePositionToParentOffset(PlayerLocalPos)`,
  the frame-start position. That cache is only refreshed when some player moved validly, so after a
  flyhack rewind (`ForcePositionTo(lastGrounded)`, violation level → 0) a lone player is forced back
  to the pre-rewind position anyway and its tick path restarts there.
- A parented player's tick path and `PlayerLocalPos` are in its parent's space; leaving a parent
  pauses flyhack, speedhack and tick distance for 5 s — see docs/server/PARENTING.md.
- **The speedhack slope allowance is dead in vanilla.** `AdjustDistBasedOnNormalsJob` is scheduled
  over `indicesForNormalSample.AsDeferredJobArray().AsReadOnly()` (AntiHack.cs:1422), which captures
  the deferred list's length (0) at schedule time. Oracle evidence: every finalize with
  `dist > budget` moved vanilla's speed distance by exactly `dist − budget`; porting it that way
  took the speed-distance drift of the first trace from 124 frames to 5 (those 5: a rewind frame). `HYP_SLOPE_ALLOWANCE` turns the as-written rule back on.
- `Vector3 ==` is approximate (squared distance < 1e-10): a batch whose end is 1 ulp from its start
  is `Same` and skips every check (GatherPosToValidateJob).
- The checks read `IsSwimming` / `IsOnLadder` / `WaterFactor` cached at the frame-start position;
  `ServerFinalizePlayers` sees them re-cached at the new one.
- `ShouldIgnore` runs where vanilla calls it — per received tick (after the parent/mount/stall
  gates, reading the *last finalized* `modelState`), in `ValidateMoves` for a path that moved
  (after `CheckModelState`: the tick's flags), and before each terrain check — and each call can
  stamp `LastAdminCheatTime`. The server keeps the finalized flags in `AntiHack::model_flags`.
- Flyhack's rewind noclip test (`TestNoClipping(pos, lastGrounded)`) runs from the feet, so on
  terrain its capsule overlaps the ground, rechecks with a ray, and usually blocks the rewind.

## API for rsf-server (integration after W2)

rsf-server depends on this crate with `default-features = false`.

```rust
use rsf_antihack::{AntiHackState, Config, MoveContext, OceanOnly, Receipt, TickInput, terrain_due};
use rsf_physics::game::GamePhysics;

let cfg = Config::default();                      // or cfg.apply(|name| convar_text(name))
let mut ah = AntiHackState::new(spawn_pos);        // spawn; ah.teleport(pos) on teleports, ah.reset() on respawn

// each PlayerTick from an awake, alive, loaded player:
match ah.receive_tick(&cfg, &TickInput { position, eye_pos, parent_matches, mounted, stalled, has_parent, who /* Subject */ }, now) {
    Receipt::Rejected { force_to, .. } => send_rpc("ForcePositionToParentOffset", force_to, parent_uid),
    Receipt::Kick(reason) => kick(reason),
    Receipt::Added | Receipt::Dropped => {}
}

// every server frame, per player:
ah.advance(frame_dt);
if ah.pending {
    let out = ah.finalize(&cfg, &GamePhysics::new(&world), &OceanOnly, &ctx /* MoveContext */, player_pos, now);
    player_pos = out.position;
    for f in &out.forces { send_rpc(f.rpc, f.pos) }  // ForcePositionTo / ForcePositionToParentOffset, in order
}
if terrain_due(&cfg, frame, net_id) && let Some(t) = ah.terrain_check(&cfg, &game, &OceanOnly, player_pos, now) {
    if t.kill { hurt(1000.0, Suicide) }
}
if let Some(reason) = ah.enforce(&cfg) { kick(reason) }
```

`MoveContext` is the latest tick's model state (flags, ducking) plus `CachedState` (swimming,
ladder, water factor, clothing/weapon/modifier speed scales, `rawTickCount`, mounted) and the
`Subject` `ShouldIgnore` reads (flying, admin, developer, spectating, invisible); the terrain check
is the caller's to skip (`ah.should_ignore(&cfg, &who, now)`).
`Env` supplies what the physics world lacks (water level, elevators, terrain ignore volumes,
entity `ShouldUseCastNoClipChecks`, other players under a flyhack probe); `OceanOnly` is the default.
`now` is `Time.realtimeSinceStartup`-like seconds.

## Oracle

```
cargo build -p rsf-antihack --features fuzz --bins
ah-replay out/antihack/<run>/run-1.jsonl.gz [--resync] [--verbose]
tools/antihack/hyp.sh "" "HYP_SLOPE_ALLOWANCE=1" "AH_CONVAR_noclip_margin=0.2"
```

1. **Record** (Windows recorder `tools/antihack-oracle.ps1`, deleted; git history; no Linux port). It deployed `tools/ahtap` (Harmony mod) into
   `C:\rust-builds\staging-25675327`, boots identity `rsf-antihack` (ports 28985-28987,
   `+server.encryption 0 +server.seed 12345 +server.worldsize 1000 +antihack.debuglevel 4`, our .map
   pre-placed), refuses if any RustDedicated runs, and afterwards kills it, deletes the identity and
   undeploys. One `ah-fuzz` connection per seed (127.0.0.1, Steam login via rsf-client's pieces).
   Server-side recording is needed because the batch a finalize validates (which ticks landed in
   which server frame) is invisible to the client.
2. **Fuzz.** `ah-fuzz` (xorshift64*, acacia's) picks legs of 0.4–3 s: walk, sprint, duck, jump
   (ballistic), overspeed (5.6–14 m/s), fly-up, hover (+2.5 m), teleport hop (1.2–8 m), wall
   (straight through the nearest static collider), dig (below terrain), fall, idle. Legal legs
   follow our physics' ground. It obeys every ForcePosition, like the real client. Tick numbers ride
   in `inputState.mouseDelta.z` (unused on foot) so labels join the server's records.
3. **Trace** (`*.jsonl.gz`, `oracle::trace`): gzipped JSON lines, floats as IEEE bits. `hdr`
   (live convars), `recv` (tick, receipt, tick-path end, `TickDeltaTime`), `fin` (batch points,
   `dt`, verdict, frame-start and post positions, model/cached state, AntiHack state before and
   after), `vio`, `ter`, `kick`, plus ah-fuzz's `own`/`mark`/`force`. Only our inputs and
   vanilla's verdicts — the collider names in `vio` are the only game data.
4. **Replay** (`oracle::replay`): receipts against `recv`; each `fin` batch through `finalize`
   (vanilla's batch is the input, so receipt and finalize disagreements stay separate); terrain
   checks at vanilla's positions; kicks. A finalize agrees when the verdict, the violation type and
   the rewind all match. `--resync` loads vanilla's state before each finalize. Mismatches are
   categorised `physics:` (noclip missed/extra, flyhack ground probe, rewind clearance, terrain)
   or `logic:`; state drift (in-air, speed distance, level) is reported separately.
5. **Regression.** `tests/trace_regression.rs` pins each committed trace's mismatch total (fails only
   when it grows; lower pins by hand) and asserts the traces' live convars equal `Config::default()`.
   Needs `out/maps/proceduralmap.1000.12345.289.map` + `out/physics/25675327/colliders.bin`
   (`RSF_MAP`/`RSF_COLLIDERS`); skips with a message without them.
6. **A/B.** `HYP_<NAME>` env toggles in the port (`oracle::hyp`, temporary) and `AH_CONVAR_<name>`
   threshold overrides in replay; `tools/antihack/hyp.sh` prints base vs each setting per trace.

## Results (2026-10-18, staging 25675327, map 1000/12345)

- 11 fuzz runs × 60 s (seeds 11-15, 21-26; `out/antihack/r3`, `r4`): 16,149 finalizes,
  ~16.2k ticks, 2,755 terrain checks. Vanilla verdicts covered: Valid, Same, Invalid by NoClip,
  SpeedHack and FlyHack (incl. rewinds), tick-distance rejections. No kicks or inside-terrain hits
  occurred (rejection keeps a player above ground; a rewind resets the level).
- Receipts: 100 % agree (`--resync`; free-running, 4 follow a fly-state cascade). Terrain: 100 %.
- Finalizes: 13,738 / 16,149 agree (85.1 %); 13,147 / 13,175 (99.79 %) without the two runs that
  wedged the player in a sulfur ore node. **Every** remaining mismatch is `physics: noclip missed`
  on `autospawn/resource/ores/{stone,sulfur}-ore.prefab` — server-spawned entities the `.map` bake
  does not hold. No logic mismatches; post-state drift 0 apart from those frames.
- Fixes the oracle found: Unity's approximate `Vector3 ==` decides Same (a 1-ulp tick is not a
  move); the dead slope allowance (above); vanilla reads the swim/ladder/water state cached before
  the move.
- A/B (`hyp.sh`): `HYP_SLOPE_ALLOWANCE=1` → 62 / 13 mismatches on fuzz-14/15 (base 0);
  `AH_CONVAR_speedhack_forgiveness=1.5` → 8 / 20. The replay is threshold-sensitive.
- Regression: `tests/traces/fuzz-{14,15,21,23}.jsonl.gz` (440 KB), pins 0/0/0/12.
  `cargo test -p rsf-antihack` (9 unit tests + the 2 trace tests, ~5 s).

## Botfarm check (batch-1, 26139947, 2026-10-29)

Owner bots (vanilla `ownerid`) and our `+moderatorid` are the same to AntiHack: `IsAdmin` is
`authLevel != 0`, so both get only the 2 s `admincheat` window after the first `ShouldIgnore`.

- **Vanilla's NoClip/SpeedHack rejections are invisible in old coverage.jsonl**: their penalties
  are 0 and the tap skipped zero-amount `AddViolation`s (it now logs them as `<type> rejection`).
  Compare ForcePosition RPCs instead (vanilla tap vs ours.jsonl, per connection): s1, s3, s7,
  s10, s11 match one for one; the harbor clutter the bots walk through rejects identically.
- The vanilla physics oracle (`tools/physics-oracle.sh`, 297 rays/sweeps at the divergent
  spots) agrees with our colliders.bin at every point but one sweep.
- Remaining ForcePosition divergences start from a different world, not a check: boxes our
  `DoPlace` placed where vanilla's refused (the bot then walks into them), deployables vanilla
  placed and we refused, and one path out of `rubble_pile_3x3_mossy` vanilla accepted (s2,
  134.28/227.60; geometry identical, cause unknown). After one divergent rejection a replayed
  client never obeys the force, so every later tick is `too_far` until the next teleport.
- Teleports match: `Teleport` = `MovePosition` (tick path reset) + `ForcePositionTo`; the
  client's stale pre-teleport tick is rejected `too_far` in both (vanilla logs ~200 units).
- MeleeHack (tick history) and CooldownHack rejections match vanilla's to the logged distance;
  the `missing client_setjustattacked` beside them is damage from other sources (cold
  metabolism, sentries), not the rejected swing. Re-checked on botfarm batch-2 (3×3 bots,
  2026-10-29) with per-user cooldown traces: the swings vanilla answered with a hit, ours
  accepted too (spear repeatDelay 1.5 s, catch-up as vanilla's); the cause table's CooldownHack
  is another bot's rejection in the same window. The hits that still differ are the victim's
  health (an earlier death), not the cooldown.

## Botfarm batch-3 (bots with entity.spawn, teleportpos, respawn; 2026-10-29)

Ported for it (server side, `entity/antihack*.rs`, `entity/cast_noclip.rs`):

- **State lifetime.** The AntiHack state is fresh per connection (`PlayerInit` →
  `OnPlayerAddedToCache`, `antihack::reset` in `player_init`); `RespawnAt` only restarts the
  tick path (`antihack::respawn`). Violations, flyhack state and `LastAdminCheatTime` carry over a
  respawn — ours used to reset all of it, granting a fresh 2 s admin grace after every respawn.
- **`ShouldIgnore` stamping.** `ValidateAgainstTerrain` runs over the whole `PlayerCache` (every
  connected player: loading, asleep, dead), so an admin's `LastAdminCheatTime` is stamped at its
  first terrain frame during the join, not at its first awake tick. Terrain checks and
  enforcement now run for every connected player; the finalize stays alive/awake/loaded only.
- **`ShouldUseCastNoClipChecks`** (`Env::uses_cast_noclip_checks`): always for VendingMachine,
  ModularCarGarage, SleepingBag, JunkPile, SlidingProgressDoor and doors/blocks with
  `useCastNoClipChecks`; doors (`AnimatedBuildingBlock`) while `Busy` or ≤ 10 s after a flags
  change or spawn; other `DecayEntity`s ≤ 5 s after `timePlaced` (DoPlace, `ChangeSkin`). Not
  stamped while loading a save (a replay window's save was live). Moving entities (velocity > 0):
  a sailing cargo ship, a flying CH47, what is parented to them, and a replay's pinned bodies; no other live vehicle.
- **Speed budget inputs** (`entity/antihack_speed.rs`): water factor, swimming and drag (re-read when
  the position changed, as `ServerCachePlayerInfo`), clothing, modifiers, crawling. The weapon scale is always 1 in vanilla.
  The water (`world/player_water.rs`) is lakes, rivers and the mainland sea with its waves, over the collider as last
  refreshed (1.8 m, ducked or swimming 1.5 m), pools, and none inside a `WaterVisibilityTrigger` (labs: the
  `.wvis` sidecar). TODO(exact): the deep sea's waves; there swimming isn't passed and drag and
  clothing are left out below sea level.
- **`EndSleeping`'s `ForceCastNoClip`** (`antihack_life::on_end_sleeping`): the feet sphere is
  tested at wake (`TestNoClipping(pos, pos)`); inside a blocking collider the player gets 1 s of
  cast-only checks (`ForceCastTime`). It counts down by `TickDeltaTime` only in `AreNoClipping`,
  i.e. only on moved, non-ignored paths: idle `Same` finalizes reset `TickDeltaTime` without
  touching it, so a bot idling 10 s after waking still gets cast checks on its first move
  (batch-3 s5, vanilla accepts). The first retry looked negative only because the rejections it
  "caused" were casts hitting colliders ours lacked (confetti cannons near the bots' spots); with
  every entity prefab baked it holds. Rejection lines now print `dt` and the cast time left.
- **Mounted ticks** (`modelState.mounted` finalized or on the tick) are dropped, as
  `UpdatePositionFromTick` does.
- Rejection log lines name the player (`[player N]`) and the blocking collider's prefab.

Replay: an `entid kill <id>` maps through the `entity.spawn` replies (`spawned <name>[<id>]`, the
k-th spawn of a name on each side, any member's; `View::same_spawn`), else through the other
members' vanilla views and our world (`tools/replay/src/remote_ids.rs`). That fixed kills of
entities no view held (the s1 vending machine that blocked a bot ~300 times); members already
awake when a window opens get no `ForceCastNoClip` from the replay's wake.

Starting inside a collider: rsf-physics already has PhysX's semantics (a ray starting inside a
convex collider, or a sweep starting in overlap, does not hit it) — unchanged, the trace
regressions too. The bigmap/batch-3 "inside a box" rejections were the missing
`ForceCastNoClip` above (vanilla defers the box to those casts) and missing colliders.

Batch-3 with these and the full collider bake, against fixed base f80a28d: differ 6571 → 6266;
batch-1 539 → 511; batch-2 10933 → 10933; bigmap-build2 1861 → 1690; bigmap-build 251 → 193.

Remaining ForcePosition divergences in batch-3 (first one per connection):
- Mount/dismount is not ported: vanilla dismounts a bot when its vehicle is killed
  (`DismountPlayer` → `ForcePositionTo`), ours never mounted it, so every later tick is `too_far`.
- Rigid bodies settle in vanilla (hackable crates, vehicles) and are cast-checked while moving;
  ours keep the spawn pose. Needs pinned poses from vanilla's `EntityPosition` stream.
- The (-188, 27.88, -18) teleport spot (mortar 6660, confetti 7570, a player corpse): vanilla
  rejects first moves toward +x/+z there that no baked collider explains (player corpses
  `player_corpse.prefab` have no colliders in the bake; unverified).
- Vehicles now have colliders at their spawn pose: the batch-3 s10/s13 MLRS blocks a bot that
  vanilla lets walk (vanilla's side panels/rigidbody state differ; pinned poses are vehicles').

## Botfarm hunt-10 (2026-11-08)

Most "too_far" loops there were cascades: a player alive in ours but dead in vanilla (or the reverse)
gets ticks or teleports the other side ignores. Fixed causes:
- Console strings decode as .NET's `Encoding.UTF8` does (invalid bytes → U+FFFD); ours dropped
  `teleportpos 0,-1e9,0 <junk>` (s8), so the player never reached vanilla's terrain kill + kick.
- A destroyed parent unparents its riders inside `Kill` (`OnParentRemoved`), while its transform
  still maps the tick path back to world space (s38: forced to a parent-local point).
- `EnsureDismounted` on death uses the replay's pinned dismount point; the vine's first point is
  under terrain, so the corpse stayed inside and a second terrain check kicked (s32).

Not AntiHack: s27's teleport loop follows a scrap heli `TriggerHurtNotChild` kill during the heli's
unrecorded spawn fall (docs/server/VEHICLES-BOUNDARY.md § TriggerHurtNotChild); s38's 1e30 tick is accepted on both
sides (admin `ShouldIgnore` grace) and vanilla folds the correction tick into the same finalize
(frame grouping). Dismount points: VEHICLES.md § Dismount points.

## Open issues

- Entity colliders: ore nodes (and every other server entity) are absent from replay's world.
  Needs the ore/tree/entity prefabs in the collider bake plus entity placement (W1's `.sav`, or the
  fuzzer logging snapshot entities into the trace) as `PhysicsWorld::add_dynamic`.
- Not modelled: water waves and the `.map` water layer (`Env::water_valid` is ocean-at-rest),
  elevators, `ShouldUseCastNoClipChecks` entities (terrain-ignore volumes and
  `Collider.excludeLayers` are baked: docs/physics/PHYSICS.md), parented/mounted paths (parent matrices), `IsInsideMesh` (`terrain_check_geometry`,
  off by default), `SampleTerrainMeshHeight` (a ray on the heightfield stands in).
- Eye checks are attack-time, not per tick: `AttackEntity.ValidateEyePos` (eye_protection 4) and
  `AntiHack.ValidateEyeHistory` (only fed at eye_protection ≥ 5) belong with W5's melee path.
- Not exercised by the oracle: kicks (`EnforceViolations`), inside-terrain kills, the tick buffer
  overflow and the stall path; unit-tested only.
- Multi-player: one player per fuzz run; `PlayerLocalPos` staleness is ported for a lone player.
