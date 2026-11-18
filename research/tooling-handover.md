# Replay tooling handover (fix-tool3)

Branch `fix-tool3` (worktree `/srv/agents/work/rf-tool3`), based on origin/master 048e10fb.
Docs: docs/net/PROBES.md § Ours, docs/net/REPRO.md. Previous handover (fix-tool1): git history.

## Done

- Empty `probe.fns.json` in repro-io runs was never a regression: every repro-io run back to
  repro-io23 has it. probes-io.toml names rsf-io graph ports (`rsf_io::trace::traced`, which only
  the vector harness listened to) and rsf-server ports that carry `#[hit]` only. Neither records.
- rsf-io `traced` → server probes: `Io::probe` (`trace::Sink`), `probe::io_sink`, attached in
  `io::with_io_lent`. Armed list = `#[port]` registry + `rsf_io::trace::names()` (build.rs
  literals + hand `COMPUTED`; test `computed_sites_listed` guards the count).
- `probe.fns.json` also has `config` and `hit_only`. The replay prints `== probes: N of M config
  fns armed; unarmed: …` (stderr and report.txt).
- `TeslaCoil.Discharge` (server side) `#[hit]` → `#[port(this = e)]`.
- Repro run dirs continue past the highest existing `r<N>`. Window markers keep `State::runs`.

- Burst pairing (`idmap::pair_in_order`, `Order::Bursts`): after nearest pairing, ≥ 2 unpaired
  ownerless roots of one prefab, as many on both sides, pair in uid order when the per-axis
  medians lie within 64 m. Medians, not per piece: in veh27 r1 one of vanilla's gibs fell
  through the world (y −288) and ours' crash site is ~40 m off. veh27 r1 on fix-vehicles27 +
  this: 0 missing / 0 extra (was 7 gibs + 11 fireballs unpaired each side); they now score
  pose, `servergib.gibName` (ours absent) and flags (vanilla 4, ours absent).
- `ColliderLibrary::load` warns on stderr when fewer `.bv4` cooked trees attach than the
  sidecar carries (`read_sidecar` returns attached + cooked). The shared 26139947 bake: silent.

## Evidence

- io31 tesla window (`out/botfarm/repro-io31/up2-r1-tesla`, offline, `--probes data/probes-io.toml`,
  `+moderatorid 7656119000000000{0,1,2}`): before = 0 paired, 18107 unprobed; after = 25/49 armed,
  7 paired, 0 unequal, 30 actions 0 differ. Output in `out/tool3/tesla2`.
- Regress arms the default data/probes.toml, which has no rsf-io fns. ballista-r10 (972 probes≠)
  and clocks3-relations (0) are unchanged.

- Burst regress (master + this): attacked-fireball, combat5-flame-s26, combat6-fire-s28,
  deaths-helispawn-s21, hurt2-helikill-s1, hurt-fire-s33, sja2-flamepin-s10, sja2-firespread-s35,
  vehicles4-helispawn-s27, events28-keycard, siege-explosive-r2, mortar-r1, events27-halloween,
  ballista-r2, decay-vehicles-s20, drops-backpack-s21, ids2-dropzero, inv4-droplos-s21: all pass.

## Open

- 18k vanilla `ItemModFoodSpoiling+FoodSpoilingWorkQueue.DeductTimeFromFoodItem` records per io
  window are unported and stay unarmed. The rest of `hit_only` (AutoTurret.SetTarget/TargetTick,
  Elevator.*, DigitalClock.RPC_SetAlarms, …) needs `#[port]` per fn. A blanket `#[hit]` →
  record would change data/probes.toml regress probes≠.
- Liquid splash targets' `<class>.WantsSplash`/`DoSplash` are not listed in `trace::names()`. They
  count only once ours records them.
- Burst pairing pairs leftover corpses up to 55 m apart (itemact-consume-s5 sheep 33071↔33074,
  batch 15); check a distance cap against vanilla uids.
- Probe-time offset (IO30, repro-io29/r3): vanilla RunConveyor run 14 at 112.3 s vs ours'
  119.6 s on the pins' clock, both 5.0 s after SvSwitch. Checked so far: `probe_report::Setup::
  vanilla_recs` warps probe `t` like tap stamps (main.rs warps recs/marks/rand/aim/clocks), and
  r3's warp is 25.2 s. Suspects: a pin reading probe.jsonl raw (unwarped), or a pin offset from
  `g.origin()` vs ours' clock start (`start_clock`). Measure: for every probe-derived pin family,
  pin time − matching wire event time across a few windows.

- io-jitter capture was overwritten (crafter run reused the dir); not re-checked live.
- keycard.entity 33168 (monument keycard held entity) and chicken.corpse 33179 missing in io-crafter.

## tool7: probe ergonomics (fix-tool7)

Done (docs/net/PROBES.md § When, § Stacks, § Call chains, § Trace):
- `when = {ent, user, prefab, frames, t, args}` both sides; turned-down calls take no seq or cap.
- `stack = N` both sides (vanilla managed frames, names normalized; ours a thread-local chain of
  `#[hit]`/`#[port]` tags, on only when a spec reads it).
- `within = "T.M"` both sides; `callees`/`callers = N` expanded from `rsre xref` by botfarm
  (`--probes` auto, cached in out/botfarm/probes-expanded/; `botfarm probes-expand` standalone).
- `+rsf.trace <toml>`: every `#[hit]` fn records params + ret into trace.jsonl; armed per fn by a
  static bit. With it off, 8 probe-heavy regress entries match their expectations exactly.

Validation (repro-tool7/r2, script `wait 8000`, config = RunMetabolism `callees = 1, stack = 4` +
UpdateEstimatedVelocity `stack = 6, when.user`): one vanilla run + one ours replay gave 29 callees
armed (2 s expansion), MoveTowards 33/33 with equal arg bits and matching chains
(RunMetabolism ← …UpdateMetabolism, and 1 from OfflineMetabolism on both), UpdateEstimatedVelocity
309/309 with callers ServerPreFinalize←FinalizeTickParallel (vanilla) ↔ ServerFinalizePlayers
(ours), ServerFall 2/2. IsGod 8 vanilla vs 4 ours (open, not chased).

Open:
- Vanilla probes are fixed at `repro up` (Harmony patches at mod load): re-arming needs a restart
  (~55 s). An RCON `rsf.probes <file>` re-patch would make it per-run.
- Ours' `#[hit]` traces carry no `ent`/`user`; `when.ent` can't select them (use `within` or args).
- Param names differ across sides (ours `rate` vs vanilla `fRate`): `when.args` is per side.
- The generic-args strip for patched generic callers (`InvokeHandlerBase\`1[[…]].DoTick`) was
  added after the last vanilla run: not seen live yet.
