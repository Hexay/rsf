# tool9 (fix-tool9, ungated)

Docs: PROBES.md § Trace, § Reading records; REPLAY.md § Which tool (3 rows), § Regression set
(`kicked`, `RSF_REGRESS_SERVER`), § Outcome cache, § Wave attribution, § Draw log, § First
divergence, § Watch.

Done (gaps file items):
1. `+rsf.trace`: `Entity`/`Option<Entity>` params and results as net ids (resolved at the step's
   end, `trace::flush`; `"e<idx>v<gen>"` if gone), `ent` = `this` else the first Entity param,
   `ret` always on, `pt` = pins' clock. Probe records unchanged (V::Ent stripped). Validated:
   combat5-flame-s26 via `RSF_REGRESS_SERVER="+rsf.trace F"`: hurt_amount (#[hit]) records carry
   `ent`, `e`, `amount`, `pt`. New `RSF_REGRESS_SERVER` env adds server args to regress replays.
2. `replay probes` / `replay watch` (`tools/replay/src/decode/`): floats decoded, filters
   fn/ent/user/field/static/t/frames, `--bits`, `--all` leaves. Used on the runs below.
3. Regress cache key hashes every `RSF_*` var (less RSF_REGRESS_KEEP/RSF_COVERAGE); same key as
   before when none extra is set. `--fresh` already existed.
4. Regress `kicked` = ours' kicks unmatched by vanilla.log's in-window kicks (user + reason);
   matched shown `(+N as vanilla)`; vanilla.log pinned for new entries, lazily copied from
   `source` for old ones. Ceilings stay valid (count can only drop). deaths3-prevlives-s3: 3
   (+20), combat5-flame-s26 / vehicles3-deepsea: 0 (+1).
5. wave-attrib bisect: a step whose merge onto base conflicts is built as base + tip with the
   pin's later own non-merge commits reverted. gf24 batch 27 (base a71550ccda, tip d85df71566):
   22 of 25 steps testable (was 2); 3 still conflict (df10ab88, 7983ccb2, 6ea681e8). Not run
   end to end with builds.
6. `TriggerBase.OnEntityLeave` in data/probes.toml + probes.auto.toml (hand section). Ours' leave
   ports are #[hit] only, so unprobed: no probes≠ move (6-entry regress below).
7. Ours' watch records carry `vt` (vanilla's clock, `clocks::frames::vanilla_now`; npc46's
   `clocks::vanilla` not on master — swap if it lands and differs); `statediff --watch --by vt`;
   firstdiv window mode pairs by vt (falls back to tt without stamps). repro-gf24 r1: tt − vt =
   81.7 ms.
8. randdiff A/B compares `at` by file only (one-line source shift is the same place).

Regress (-j 2): bagpose-savedlaunch-s6, combat5-flame-s26, deaths3-prevlives-s3,
vehicles3-deepsea, siege-wire-s4, ai8-roam2 all PASS; only `kicked` moved (down, paired).

Left: wave-attrib keeps no run dirs; Oxide-ref RSF_WATCH; trace arg fields (item name);
plugin hook-caller Rust call site; FSM tick times in statediff; probe early-init trap; rsre
PortTags `+`; TOD_Sky watch statics unregistered on master (gf24's branch has them?);
tools/replay/src/main.rs is 334 lines (was 332) — split due.

# tool8 (fix-tool8, ungated)

Docs: REPLAY.md § Which tool, § First divergence, § Watch (Series), § Diff engine (`--ab`);
PROBES.md § Re-arming a running vanilla; REPRO.md (`run --probes`); METABOLISM.md (`+rsf.climate`).

Done:
1. `firstdiv` window mode (`mode_of`: det / A-B / window): draws via randdiff's vanilla mode
   (pins.json), watch stream (`statediff::watch::firsts`, by tt in windows, frame+offset else).
   ai8-roam2 window vs last-3975638: earliest draws f5 RustNavMeshAgent.SampleConnectedPositions
   call 0 Incomplete (same as `randdiff`). repro-gf24 r1 vs r1/replay: watch f26
   TOD_Sky timeFraction/Cycle.Hour (15618 frames differ; ours' Hour flat: gf24's climate setup).
2. `statediff --watch --series all|diff [--max N] [--static P | --ent --field]` (`watch/series.rs`);
   statics report frames differing. gf24: `--static TOD_Sky.Instance.Cycle.Hour --series diff`.
3. `statediff --ab <run A> <run B>` (end saves; also with `--watch`), ids A→vanilla→B
   (`IdMap::compose`, B's table only). Not tried on a real moved entry yet.
4. Ours-only watch field `rsf.pinned` (puppet/track/updates/stationary; `watch/pinned.rs`).
5. SpawnGroups.Count: reader now counts registered groups + individuals outside lockstep
   (`spawn_handler_count`; `unregister` clears `registered`). On bigmap windows ours still reads
   0: real data gap, spawngroups.json is world 1000/12345 ("spawn groups: data is for world
   12345/1000 … none"); needs a 2000/2026 truth spawngroups dump. IsGod 8 vs 4: not a behaviour
   divergence (pure, false both sides); vanilla RunMetabolism calls IsGod twice per tick
   (PlayerMetabolism.cs:292, :341), ours once (metabolism/update.rs:123 caches `god`); ours'
   IsGod is `#[hit]` only, so probe pairing drops it.
6. RCON `rsf.probes <toml>` re-patches vanilla probes live (tools/tap ProbeArm.cs; marker record
   in probe.jsonl, seq continues); `repro run --probes F`. Validated on a live vanilla (DoTick ↔
   DoHeartbeat swap); `repro run --probes` end to end not run.
7. `+rsf.climate <path>` (`config.climate`, default `DEFAULT_CLIMATE`).
8. config.rs → config/{mod,args}.rs; visibility.rs → + visibility/visible.rs.

Regress (-j 2, RSF_WATCH statics on): ai5-roam, ai7-roam, ai8-roam2, deaths-npchits-s14,
deaths2-npchits-s9, sja3-npcshots-s25 all PASS ("better" on two = tomls lag master).

Second batch: port tags keep `+` (rsf-port, porttags), so nested-type fns arm under
`+rsf.trace` (ai10-critters: 2496 `CritterAnimalFSM+Trans_NoPlayerConnectionsInRange` records,
none before). Trace `t` is not a bug: boot-frame records sit at the epoch, later ones advance
(npc46 t2: last at +96.7 s). Selective-gate coverage of the 33 `+` ports refreshes as entries
rerun; PortTags.cs (rsre ledger) still truncates at `+`.

Open: wave-attrib bisect on pins ending in a master merge (tool-gaps-next.md); the rest of
tool-gaps-next.md; `statediff --ab` on a real moved entry; `repro run --probes` live; IsGod `#[port]` + a
second call to match vanilla's count; bigmap spawngroups truth; firstdiv probes/invoke streams;
NavTap still load-time only.
Tool gap (gf34, 2026-11-20): captures with frame records (`clock_ticks.frames`) could run `+rsf.framegrid` by
default; free-clock frames are packet-driven, so sub-frame phase is unmodelled (research/gatherfarm-handover.md § gf34).

# Replay tooling handover (fix-tool4)

Branch `fix-tool4` (worktree `/srv/agents/work/rf-tool4`). Docs: docs/net/REPLAY.md § Which tool,
§ Spawn stream (Parent and position), § First divergence, § Wave attribution.

## Done

- `spawndiff` compares paired spawns: parent at the end of the spawn frame (vanilla id through the
  pairing map) and roots' positions (`--pos-tol`, 0.01 m). `parent` events added to both spawn
  logs: tap `SetParent` postfix (uint-bone overload) and ours `spawnlog::parented`.
- Finding: events39's ghost-ship scientists can't be named from existing captures. Vanilla's
  `NPCSpawner.attachToParent` SetParent runs after `Spawn` (`PostSpawnProcess`), so ds39 shows
  every scientist2 at `parent: 0`. Pre-fix ours (out/ev35) also has 0, so nothing differs. Post-fix
  ours (out/ev40/ours-a1) lists 24 scientist2 under "parented only in ours, unconfirmed". The
  synthetic test `an_unparented_ghost_ship_scientist_is_named` covers the case with parent events.
  TODO: a deep-sea vanilla recapture with the new tap, to check the tap side.
- Real data, ds39 vs ev40/ours-a1: 10 sofaseat "other parent" at f40. Label pairing matched seats
  to other sofas, so the seats spawn in a different order. Also 110 root positions beyond 1 cm:
  NPCs that settle in their spawn frame, plus statics paired out of order.
- `replay firstdiv`: one `STREAMS` entry per stream (spawns, draws). tool5's watch.jsonl plugs in
  as one more entry (TODO in `firstdiv.rs`). Tried on ds39/ev40 and on ai5-roam A/B (draws part at
  MotorRowboat.ServerInit, line 176/177).
- `tools/wave-attrib.sh` (+ `-bisect.sh`, `-report.sh`). Validation on wave 20261118-153317
  (out/attrib/20261118-153317-run1/log.txt). Base passes everything. Base + fix-gatherfarm21-pin
  reproduces exactly the 3 FAILs (state≠ 74/97/67, the wave's numbers). npc41 and veh35 leave
  the 3 FAILs at base's numbers. The 5 timeouts pass on merged when re-run, except rotport, which
  timed out again at ~50% memory pressure. The veh35 build path worked (174 s).
- Bisect lesson: the first run judged "numbers off base's". Step 52a398ec moved ids3-spoil the
  other way (state≠ 65→63, PASS), so that criterion would have stopped before 5742fa3e. The bisect
  now judges FAIL verdicts against the merged tree's tomls.

## Open

- Bisect validation (expect FIRST BAD 5742fa3e) was not finished. Re-run
  `tools/wave-attrib.sh out/merge-wave/20261118-153317` in the background. Base/merged/pin
  binaries are cached (out/attrib/bin), and so is step 52a398ec.
- Wave 20261118-165801 (b23) was not run.
- firstdiv streams still to add: watch (tool5), probes, invoke registrations.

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

## tool5: per-frame watch (fix-tool5, ungated)

- Built: `+rsf.watch`/`RSF_WATCH` (ours `crates/rsf-server/src/watch/`), tap `WatchTap.cs`,
  `replay statediff --watch` (`tools/replay/src/statediff/watch/`). Docs: REPLAY.md § Watch.
- Validation: repro r1 (`out/botfarm/tool5/r1`, animals.txt on bigmap, origin/master base, so
  npc43 is not in it). `statediff --watch r1/watch.jsonl r1/replay --skip @FSM,baseNetworkable.group`
  names rabbit 12669 `baseEntity.pos.y` at f59418/2232 (vanilla 26.565144, ours 26.456594)
  and 12668 at f59420 (vanilla 25.726517). That is npc43's wake warp (25.7265), with no
  rebuild. `--around 3` prints the series.
- Open: in that run, rabbits' `baseNetworkable.group` differs from the window's first frame
  (12668, 12669) and `SpawnHandler.Instance.SpawnGroups.Count` reads 302 vs ours 0 (no group tick
  outside lockstep). Neither is checked yet. Ours' FSM labels may not equal vanilla's
  `FSMStateBase.Name`: rsf-ai has `WaitForNavmesh`, vanilla's rabbits report `WaitForNavMesh`.
  Check before relying on the field.
- Open: register more ours `watch::Field`/`Static` readers as hunts need them, named by vanilla's
  path. Vanilla samples after ServerMgr.Update, so expect ±1 frame. Watch saves on vanilla may
  add probe records.

# tool6: generic oracle + differential fuzz (fix-tool6)

Usage: docs/truth/TRUTH-EXTRACTOR.md § Oracle. `task oracle` (in `task vectors`), `task oracle:run`.

## Done

- C# `OracleRunner`/`OracleGen`/`OracleValues` (truth mod, `RSF_TRUTH_ONLY=oracle`), `oracle spec`
  bin + `rsf_vectors::oracle::check`, `tools/oracle-run.sh` (world 1000/12345, port 28955; truth-run.sh
  gained `PORT=` and copies `*.jsonl`).
- CurveOracle as config (`curve-climate`, `curve-random`): one boot ran both; all 205 shared inputs
  bit-identical. CurveOracle.cs + its TruthMod line are kept identical to fix-gatherfarm22 so that
  merge is clean; delete both after it lands.
- Ported one-offs: MathOracle (`mathf-repeat`, `mathf-delta-angle`, `quaternion-look-rotation`: exact),
  PhysicsOracle's GetHeight (`terrain-height`: 3400/3400 exact), TodDump's sun (`tod-celestials`,
  set/read). MortarOracle/DropOracle not ported: they need a spawned entity + physics scene per pose.
- Fuzz targets: `mathf-round-to-int`, `mathf-ceil-to-int` (rsf-farm), `mathf-smooth-step` (rsf-io),
  `quaternionex-look-rotation-forced-up` (rsf-server math::rot + spawn::quat).

## Findings (2026-11-18)

- Fixed: rsf-farm `round_to_int`/`ceil_to_int` saturated; Mono's `(int)double` gives int.MinValue for
  NaN / out of range (e.g. CeilToInt(5.10736e31) = -2147483648; 593 ceil rows). Now exact.
- `QuaternionEx.LookRotationForcedUp`, non-unit `up`: math::rot 1134/3024 exact, spawn::quat 168/3024
  (1-1374 ulps), e.g. fwd (0.5012111, 0.8598856, 0.5854864) up (-0.058572706, 0.7573789, 0.4907803):
  ours w 3f32b700, vanilla 3f32b6ff. fwd (1e-6, 1, 0) up (0, 1, 0): rot returns identity, vanilla
  (-0.7071068, 0, 0, 0.7071068). Open: which callers pass non-unit up; fix the ports.
- `metabolism::sun::celestials`: 5/1310 rows off 14-134 ulps, e.g. 2025-12-21 hour 1.0831529
  (3f8aa4c1): azimuth ours 43422ec9 vs 43422ebf. Open.
- `known` (report-only) on curve-climate/curve-random (gf22 port), forced-up, tod. Drop `known` when fixed.

## Open

- Live `this` = first FindObjectOfType only; no "all objects of type" selector yet.
- No per-row entity spawn; MortarOracle-style oracles need `this = { spawn = prefab }` + reset.
