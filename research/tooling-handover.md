# Replay tooling handover (fix-tool1)

Branch `fix-tool1` (worktree `/srv/agents/work/rf-tool1`), based on origin/master e21ff79b.
Docs: docs/net/REPLAY.md § How it works (uid sequence; `gone`).

## Done

- DoPlace net ids: `entity::id_pins::before_place` (called from `building::spawn::spawn_construction`)
  takes the uid of the nearest unclaimed fresh world pin (`at` set) of the placed prefab within
  0.5 m, via `NetIds::take_next_as`. Chosen over mapping draw tags through the idmap: the idmap
  only exists after the replay, while a pinned id lines up everything keyed by net id (DoTick
  jitter, `rand` tags, wire ids). Test: `tests::net_ids::a_doplace_takes_the_nearest_fresh_pin_of_its_prefab_once`.
- `gone` spares end-save survivors: `multi_pins::spare_survivors` (with `--save-end`). A bot's
  death right before a window moves its items into a backpack; vanilla sends `EntityDestroy` for
  their held entities (subscriber leave), and `world.rs` read that as a kill, so ours killed them
  at startup and its end save lacked them. Not fixable by save time: hunt-9 s39's start save
  predates its start mark and grazed grass 29570 really died in between.

- Burst pairing (`idmap::pair_in_order`, `Order::Bursts`): after nearest pairing, ≥ 2 unpaired
  ownerless roots of one prefab, as many on both sides, pair in uid order when the per-axis
  medians lie within 64 m. Medians, not per piece: in veh27 r1 one of vanilla's gibs fell
  through the world (y −288) and ours' crash site is ~40 m off. veh27 r1 on fix-vehicles27 +
  this: 0 missing / 0 extra (was 7 gibs + 11 fireballs unpaired each side); they now score
  pose, `servergib.gibName` (ours absent) and flags (vanilla 4, ours absent).
- `ColliderLibrary::load` warns on stderr when fewer `.bv4` cooked trees attach than the
  sidecar carries (`read_sidecar` returns attached + cooked). The shared 26139947 bake: silent.

## Evidence

- io-crafter (`out/botfarm/repro-io25/r4`, offline; command = the `repro:` line in its replay.log):
  on fix-io28 + this: crafter 33169 = vanilla's, storage contents equal (8 crafts), actions 1/41
  (the known doplace), state missing only chicken.corpse + keycard.entity (keycard: a monument
  keycard spawn ours doesn't make). Before: crafter 33166, 3 storage diffs, 9 missing.
- Filtered regress (master + this): building-demolish-s1, build2-portal, decay-foundation-s24,
  held-loot-s39, drops-backpack-s9, deaths3-prevlives-s3, siege-wire-s2, items2-uids-s8,
  ids3-spoil, spawns-unsaved-s4, alloweditems-workbench-s39: all pass.

## Gotchas

- A first "gone empty for live saves" attempt failed alloweditems-workbench-s39 by one
  overgrazedarea (the real kill above); the base-vs-new state group diff found it.
- `take_next_as` is a no-op when ours already issued the id (s39: ours' item_create took 45790,
  vanilla's foundation id), so a placement after an extra take of ours still drifts.
- A placed entity whose first snapshot is already parented isn't a world pin (`world.rs` skips
  parented roots): its DoPlace gets no id pin.

- Burst regress (master + this): attacked-fireball, combat5-flame-s26, combat6-fire-s28,
  deaths-helispawn-s21, hurt2-helikill-s1, hurt-fire-s33, sja2-flamepin-s10, sja2-firespread-s35,
  vehicles4-helispawn-s27, events28-keycard, siege-explosive-r2, mortar-r1, events27-halloween,
  ballista-r2, decay-vehicles-s20, drops-backpack-s21, ids2-dropzero, inv4-droplos-s21: all pass.

## Open

- Probe-time offset (IO30, repro-io29/r3): vanilla RunConveyor run 14 at 112.3 s vs ours'
  119.6 s on the pins' clock, both 5.0 s after SvSwitch. Checked so far: `probe_report::Setup::
  vanilla_recs` warps probe `t` like tap stamps (main.rs warps recs/marks/rand/aim/clocks), and
  r3's warp is 25.2 s. Suspects: a pin reading probe.jsonl raw (unwarped), or a pin offset from
  `g.origin()` vs ours' clock start (`start_clock`). Measure: for every probe-derived pin family,
  pin time − matching wire event time across a few windows.

- io-jitter capture was overwritten (crafter run reused the dir); not re-checked live.
- keycard.entity 33168 (monument keycard held entity) and chicken.corpse 33179 missing in io-crafter.
