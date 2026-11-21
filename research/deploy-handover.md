# deploy1 handover

Worktree /srv/agents/work/rf-deploy1; clone 26139947-deploy1, port 29840. Earlier checkpoints
(signs … fix-deploy9): see research/deploy-handover-1.md.

## Siege deploy chain (fix-deploy10)
- hackcrate-loot (hunt-2/s7) #91–#115, #67/#108: ballista AreaCheck box 2 (0x68a30101) overlaps
  MLRS `Rotator/hRotator/vRotator/Shared_vrot_col` by 0.025 m in vanilla only; ours held the
  rotator colliders at the prefab pose. `vehicle/mlrs/colliders.rs::place` re-poses them on every
  realign (vanilla `physics.autosynctransforms` = next query sees it). Off the fixed grid
  (window replays) MLRS now runs `quiet_realign` (rotators + colliders, no casts/sends).
  differ 43 → 29, unpaired vanilla probes 1602 → 32; accepted (receiveaimdir cause #64 back,
  ballista 33521 aimDir now near vanilla). Pushed be5b0bfb.
- Evidence: vanilla scene dump `ORACLE=scene tools/physics-oracle.sh` (out/deploy1/scene-s7-end.txt).
- #47 extra "Not in terrain" toast: vanilla's failing mod is a SocketMod_Grouping (children
  wantsInTerrain=false, all 13 IsInTerrain true); CheckSocketMods takes the grouping's own
  (empty) message, so no toast. Ours kept the child's error.
- proj2-pitchsetter conn 3 #42 (missing spawn homing_missile_launcher) is a clock-phase cause:
  8 Hz player-update phase vs Time.time lag (owner gatherfarm30), not a missing call. Report t
  + 5.315 = tap t. Vanilla: DoPlace in 36.6868, the 0.125 s update (26237, 26291, launcher 35693
  first seen) out 36.6876 same frame; ours sends it 4.5 ms before the replayed DoPlace (5.3 ms
  early on the inbound offset +0.6157), so the spawn falls in #41. Ours' phase drifts −1.8 ms
  (32.9 s) → −4.3 ms (36.7 s). Not allow-listed. The stag row is gone.
- Open: #98 missing codelockedhackablecrate (pre-existing).
