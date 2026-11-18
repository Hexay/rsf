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

## Evidence

- io-crafter (`out/botfarm/repro-io25/r4`, offline, `tools`-free command in REPRO.md `repro:` line):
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

## Open

- io-jitter capture was overwritten (crafter run reused the dir); not re-checked live.
- keycard.entity 33168 (monument keycard held entity) and chicken.corpse 33179 missing in io-crafter.
