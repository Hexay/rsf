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

## Evidence

- io31 tesla window (`out/botfarm/repro-io31/up2-r1-tesla`, offline, `--probes data/probes-io.toml`,
  `+moderatorid 7656119000000000{0,1,2}`): before = 0 paired, 18107 unprobed; after = 25/49 armed,
  7 paired, 0 unequal, 30 actions 0 differ. Output in `out/tool3/tesla2`.
- Regress arms the default data/probes.toml, which has no rsf-io fns. ballista-r10 (972 probes≠)
  and clocks3-relations (0) are unchanged.

## Open

- 18k vanilla `ItemModFoodSpoiling+FoodSpoilingWorkQueue.DeductTimeFromFoodItem` records per io
  window are unported and stay unarmed. The rest of `hit_only` (AutoTurret.SetTarget/TargetTick,
  Elevator.*, DigitalClock.RPC_SetAlarms, …) needs `#[port]` per fn. A blanket `#[hit]` →
  record would change data/probes.toml regress probes≠.
- Liquid splash targets' `<class>.WantsSplash`/`DoSplash` are not listed in `trace::names()`. They
  count only once ours records them.
