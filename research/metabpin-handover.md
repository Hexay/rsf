# Handover: fix-metabpin

Worktree /srv/agents/work/rf-metabpin, branch fix-metabpin. Scripts: out/metabpin/scripts/ (`python3 <script>`).

## (a) Metabolism tick cadence from UpdateMetabolism sends (pushed)
- Change: users without `PlayerMetabolism.RunMetabolism` probe records get pins `metabolism_rpc_ticks_by_user`
  (tools/replay/src/metab_cadence.rs). Owner sends (RPC entity = session own_id) are chained at 2.125 s
  (17 admissions), or 4.25 s when the middle tick sent nothing; t = send − 0.2 ms, delta 1.0625.
  rsf-server metabolism/pins.rs `pinned_tick`: a pinned tick suppresses the player's own count only for
  `RPC_HOLD` (2.0625 s) before it. Anywhere else the own count runs, which also covers ticks that sent
  nothing. The offline path (`due_ticks`) is unchanged.
- Facts:
  - Vanilla SendChanges sends only when changedMask ≠ 0, dirty, or a full snapshot, so many ticks send
    nothing. Example: metab2-posy-s24 user 0 has 49 probe ticks and 1 send.
  - Every probed online tick has delta 1.0625, chain-first ticks included (1626/1626).
  - Connected sleepers tick offline (`OfflineMetabolism`, delta 2.0) and those ticks also send.
  - RPC − probe lag: p5 0.24 ms, median 0.45 ms, p95 2.6 ms, max 9.9 ms.
  - Tick gaps in 0.125 s steps: 17 (7970), 34 (300), 18 (243).
- Hold-out, offline (holdout.py --tol 0.02 --steps 17,34; 153 probed entries): precision 97.7%, recall 91.3%
  of the ticks that sent anything. The false ticks are mostly temperature-r1/r2, where the probe lacks the
  entity.
- Hold-out replay (8 probed entries with the probe hidden; out/metabpin/hold-{count,rpc}, metabsum.py
  bag-matched sends):
  - sends equal to vanilla: probe pins 261, RPC pins 241, own count 149 (of 401)
  - differ: 121 / 121 / 168
  - state≠: 1531 / 1541 / 1553
- Send-lag sweep: 0.45 ms and 3 ms were no better (lag-hold-*, lag-tgt-*).
- Full A/B (out/metabpin/full2; A = 1032f10c6, archive 3b3d8db25; B = eddd2b77b):
  - 252 changed (pins.json); 83 moved other outputs
  - 20 better, 0 worse, 0 FAIL
  - metabolism sends equal to vanilla over the 83: 1465 → 1726 (vanilla 2418)
  - ai8-roam: state≠ 49 → 48, 6/6 sends equal; its gridphase accept is undone
  - ai5-roam: 50 → 49; events27-halloween: 31 → 24; io-fuelgen-s10: 20 → 14; siege-wire-s1..s4: differ −1..−2
- Not fixed:
  - antihack3-vineterrain-s32, metab-lifestory-s3, deaths4-corpseorder-s8 have probe ticks for every user,
    so this change doesn't move them. Their cause is the window-start lead below.
  - A deferred first pinned tick: when ours' admission clock falls between the vanilla tick's probe time and
    its send, the tick runs a frame later. The full snapshot then goes out on its own, one extra send
    (frames-hunt-r11, mutate-r1-tt).

## Window-start full snapshot (fix-metabstart, pushed)
- The lead above was mostly wrong. deaths4's conns 1–3 are in-window reconnects (EnterGame at clock
  0.46/2.7/5.3 s), not preconnected. Most window users' first vanilla send is itself a full Save; a Save has
  no changedMask (field 15).
- Fixed: when vanilla's first in-window owner send is a delta, its player never needed a full snapshot
  (vanilla marks one only at ServerInit and RespawnAt). Ours' loaded player was dirty from `Reset`
  (metabolism/mod.rs:93) and sent Save, shifting every later send.
  - Pins `metabolism_sent_users` (metab_cadence::sent_users).
  - EnterGame: metabolism::pins::take_sent clears needs_full/dirty and seeds the mask baselines from the
    loaded values.
- Full A/B (out/metabpin/full3; A = a9bc8f734, B = 8b6419cdc): 255 changed (pins.json); 90 moved
  ours.jsonl. Regress lines are identical on all 255. Metabolism sends over the 90: 9027 → 8894 (vanilla
  8752), bag-equal 6229 → 6239.
- Still unexplained: the temperature state≠ behind the gridphase accepts on antihack3-vineterrain-s32,
  metab-lifestory-s3 and deaths4-corpseorder-s8. All their users are probed, so this isn't a tick-cadence
  cause. Queued after (b) and (c).

## Leads
- (b) split-frame double flush and (c) IO createdThisFrame: out/subs2/handover-gridphase.md.
