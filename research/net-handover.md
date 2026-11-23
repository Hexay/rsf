# Net handover (continues research/core-handover.md, which is over 300 lines)

## Mount pins taken by the wrong request (round 7, fix-dismount)

Entry herd2-puppetpose. rsfbot1 (ours ConnId 2) was kicked at 10.33 s: InsideTerrain 200, y 3.42 vs terrain 4.40.
- First divergence: conn 2's action #26 `RPC_WantsMount` on vine 34286 (7.021 s). Vanilla refused it. Vanilla
  mounted the player at #29 `SV_Descend` (7.967 s): `VineMountable.Descend` (VineMountable.cs:531-546) turns the
  vine On, then `ProcessMovement` with no launch points runs `DismountAllPlayers` (VineMountable.cs:389-397).
  The pins show the mount and dismount 3 ms apart.
- What ours did: `vehicle::pins::outcome` took any mount pin up to `AFTER` (1.0 s) after the request. So #26
  took #29's pin, 0.95 s early, and left the player on a vine that was not On, at y 3.42.
  `AntiHack.ValidateAgainstTerrain` (AntiHack.cs:954-986) then killed and kicked it. The #31 `rpc_leavetable`
  "vineswingmountable vs player destroy" is that kick as conn 1 sees it.
- Fix: vanilla mounts inside the request's handler (`BaseMountable.MountPlayer` →
  `SendNetworkUpdateImmediate`, BaseMountable.cs:659-707). The tap stamps each `in` packet with the frame
  that handled it (`tt`).
  - `tools/replay/src/vehicles.rs::mounts` writes `after` = the `Time.time` of the frame that handled the
    client's last packet before the change.
  - `MountPin::due` takes the pin only on or after that frame's step (`clocks::grid::reached`).
- Rejected: comparing on the pins' clock (cf3293a68). Ours handles a frame's packets up to about 1 ms before
  the pins' clock reaches that frame, so 22 entries failed (vehicles-ramupdate differ 97 → 135).

Proof: commit-built binaries. A = out/bin/23e07639e… (master + the probe tally only, never pushed);
B = out/bin/5aaf7c49a…
- Control (A vs a copy of A, 8 entries): identical.
- Wide A/B over the 139 entries that mention mounts: every pins.json moves (new field). Behaviour moved in 4:
  - herd2-puppetpose: differ 108 → 34, kicked 1 → 0, state 265 → 168, 81 causes gone. snapcount L1 3919 → 194.
  - deaths3-mountpickup-s33: probes≠ 1446 → 365.
  - deaths4-corpseorder-s8: same verdict.
  - worlditem-spoil: differ 86 → 83, probes≠ 105 → 272 (accepted, below).
- worlditem-spoil accept: base took the mortar ballista's mount pin one request early (#135). Head takes it at
  the RPC vanilla mounted at (tap 831.511 `RPC_WantsMount`, own snapshot 0.85 ms later).
  - Totals: base 171 paired / 105 unequal / 250+387 unpaired; head 393 / 272 / 28+3.
  - New report "site" lines, head unequal by site, all BallistaGun aim chain: ClampYaw 80, ClampPitch 79,
    RotateBallista 54, UpdateManualAim 26, MoveMountAnchor 25, TryRotate 6, CanSeeFirePoint 1, OnPlayerMounted 1
    (pitchTransform.forward, 1 ulp).
  - Sampled values are 1-9 ulps (aimDir 0x3f02fd76 vs 0x3f02fd7c), the known BallistaGun aim gap (memory:
    ballista-aim-exactness).
  - Mount sites: IsSeatClipping 0 unequal, unpaired 81/54 → 28/3.

Still unchecked, keeping the old 1 s window. Close these in round 8 with frame-stamped recaptures:
- 79 mount entries without a frame grid (list: out/dismount/nogrid.txt, `grid=0` rows; e.g. vehicles-ramupdate,
  mortar-r*, siege-wire-s*, vines-descend-s11, netvis-dismountkill, ballista-r5/r10).
- 7 entries with a grid where some pins have no `after` (no stamped packet before them): corpse-gather-s1 3/12,
  hurt-chainsaw-s25 2/6, hurt-fire-s33 5/12, hurt2-helikill-s1 3/12, inv5-weaponmod-s30 1/2, mount-staletick
  1/14, proj-water-s4 1/14.

## ai8-herd 31029: one extra ordered copy at the respawn's EnterGame (round 7, not fixed)

On master 259d7137f (after fix-tapframes) the entry PASSes with 0 differ. snapcount still shows 31029 sent to
conn ...382 twice by ours (13.570, 13.578) and once by vanilla (13.572).
- `replay joins`: vanilla's second EnterGame batch (e872, g+480, FL) is at Ready +0.079 [phase 87]. Ours' is at
  +0.087 [phase 94], one vanilla frame later. Ours' +0.079 step holds `e2`: the puppet steps' direct sends of
  vanilla's batch copies, which ours' late batch then repeats.
- Pins: `enter_games_by_user` = [0.2593, 0.3361] (pins' clock). Ours' second EnterGame logs at Ready +0.087
  (≈ 0.3449), so ours runs it after the pinned 0.3361. `update_phases_by_user` = [[0.25966, 0.0883], …].
- Next: find why `entity/loading.rs::enter_game_of` (run at the player's update, `admission`) lands on the
  frame after the pinned EnterGame. Suspects: the update-phase gate vs `enter_games` on the grid. Once it is on
  vanilla's frame, a step whose entity sits in the viewer's SnapshotQueue should pose only. That is the
  rejected "skip unsubscribed viewer" rule done right, keyed on ours' queue, not on subscription.

Tooling: probe totals now carry `by_fn` (unequal, unpaired per site), and report.txt prints a `site` line per
site (tools/replay/src/probes.rs, probe_report.rs).

Files read: VineMountable.cs:205-460, 519-712; BaseMountable.cs:540-830; AntiHack.cs:954-1053;
BasePlayer.cs:4790-4810, 13655-13680; rsf-server vehicle/vine.rs, vehicle/mount.rs:120-300,
vehicle/dismount.rs:120-200, vehicle/pins.rs, clocks/grid.rs, entity/antihack.rs:120-260; tools/replay
vehicles.rs, client.rs:60-135, multi_drive.rs:265-290.
