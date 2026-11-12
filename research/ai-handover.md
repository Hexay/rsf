# AI port handover (branch fix-ai9, worktree /srv/agents/work/rf-ai9)

Task: port the Gen2 animal AI decision layer exactly (research/porting-plan.md system 7).
State, oracles, boundary, server wiring: docs/server/AI.md. Recon: research/ai/*.md.

## fix-ai10

- Frame grid (goal 1), opt-in: `+rsf.framegrid 1` / regress `frame_grid = true` /
  `RSF_REGRESS_FRAME_GRID=1` (REPLAY.md § Frame grid, `clocks/grid.rs`). Trial on all 165 vs the
  free clock (fix-ai9 binary): 111 unchanged (all free-clock entries + 9 grid ones), 10 better,
  23 worse, 21 mixed; differ 7719 → 7812, state 35548 → 35777, probes 83672 → 85784. Opted in:
  the 7 better with no action-level away-move (ai8-roam, ai8-roam2, corpse2-ownerpair-s28,
  ids3-spoil, metab-respawn-s30, metab2-posy-s24, msgs-holster-s36).
- Fixed on the way (each was an away-move): end save on the world clock (exact step kept; the
  packets' clock is ours' late opening ahead, loot-countdown 72 ms: saving on the grid frame put
  every timer 24 ms off); joiners' handshakes step on arrival (a 0.125 s save-hitch frame
  delayed every join); member disconnects in the frame of their last send (+1 frame of life
  seconds on 33 entries).
- Left (away-moves, not accepted): mount-dpvshallow +38 (first: `destroy(other)` ×3 extra at
  conn …4385's join, then other players' destroys/deaths), deaths4-sleeperwound-s23 +11 (a
  PlayerRepelTrigger hurt tick 1 s early: the player enters the ram's trigger a physics step
  earlier: fixed-step phase `body_pins::next_fixed_step` vs grid frames), deaths4-corpseorder-s8
  +12/state +90, rotport-canrotate-s36 +11/state +36, probes on life6-lifeclock (+982),
  proj2-pitchsetter, inv5-weaponmod, hurt-fire, build2-portal. Lead: the world clock (timers,
  fixed steps, ClockTap ticks) and the packets' clock differ by ours' late opening (δ = open −
  frame_origin mapping, tens of ms); on the free clock steps at every packet hid it, on the grid
  frames sit on the packets' clock. Per-entry tools: `tools/regress-keep.sh <tag> <bin> <entries>`
  (copies report.json before shared prunes), `tools/actdiff.py`, `tools/statemoves.py`,
  `tools/replay-with.sh` (an entry with another binary).
- mortar-r12 has no frame records (free clock, unchanged 1676); deaths4-sleeperwound-s23 and
  hurt-chainsaw-s25 get worse on the grid (above), so they stay off it.

## fix-ai9

- Frame splits from pin deadlines, tried and reverted. (a) No pin deadlines (a step applies
  events due earlier before its packets, those due at it after): mortar-r12 pinned 1676 → 1232,
  but 48 of 165 entries moved by ±1–5 (35 better, 48 worse): the 240 fps grid restarts at every
  step (`now + FRAME`), so dropping the deadline steps re-phases every frame after them (chicken
  destroys, subscription updates move across action windows). (b) Keep the deadline steps but
  skip ballista ServerTicks in them: mortar stays 1676, so its 1232 is grid phase, not the dt
  split. The real fix is ours' frames on vanilla's frame times (`clocks::frames` data; only 63 of
  167 entries have `save_rt` frame records; older ones only the packet frames `frames.rs`
  derives) — expect a full-set re-ratchet. mortar-r12, deaths4-sleeperwound-s23 and
  hurt-chainsaw-s25 are back on pins with accepts at their pinned numbers (1676 / 100 / 32).
  Their pinned gaps: deaths4 conn …868 #89 one extra player hit (a projectile hit lands one
  action early), chainsaw two extra `destroy chicken` (#7, #89).
- Restore: after-save entries keep their own pose (28817 first roam dest 86.7 m → 0); FSM refresh
  phase walked over vanilla's frames. aicmp states master → fix-ai9: ai7-roam 141→161/196,
  ai8-roam2 116→152/207, ai8-herd 117→136/171, ai8-hunt 92→97/116, ai6-roam 78→82/119.
- Tried, reverted: brains on vanilla's clock (hold at `frame_origin` until ours opens the window,
  then o + pins' clock; ours opens 0.03–0.08 s late). Early entries became exact but roam
  arrivals then cross a 0.5 s refresh later (ai6-roam 82→67). Roam walks still end up to ~1 s
  early/late (28817: 13.1 s vanilla vs 12.0 s ours): the locomotion is the next lead, not timing.
- Prefab records added (`data/repro/hunt-bears.txt`, god hunt with stags/boars/polar bears
  cleared over RCON first): Bear/PolarBear Flee + Dead, PolarBear Sleep, Boar Attack/Cooldown.
  Stag Chase/Attack missing: NPCTeam_Deer fears players and attackers, so a stag chases only when
  every Flee point is in water (State_Flee failure); ~27 stag flees never failed.
- `ai9-bears` (live, out/botfarm/ai9/r3): bears 27805/27807 die through vanilla State_Dead;
  ours' 27807 keeps attacking (vanilla Flee 15.6 → Dead 19.9): the bot's hits miss ours' bear
  (strays at 16 s). aicmp 83/142 (pinned with the reverted no-deadline build).

## fix-ai8

- Corpse: vanilla's server State_Dead has no death clips; the corpse spawns at CenterPoint and
  BaseCorpse.SetupRigidBody launches it (ported, `animal/corpse.rs`; replay pins animal corpse
  tracks, claimed by parent id). Pinned: loot-countdown 70→64, tapclock-saveclock-r2 106→99.
- The 3 WARN entries stay `live_animals`: pinned they still miss (mortar-r12 probes 1676 vs 1232:
  RotateBallista dt follows frame splits from puppet deadlines, neither pins nor live match
  vanilla's 3/446; deaths4 differ 100 vs 99, slotmachine cause; hurt-chainsaw chicken destroy
  cause). Not the corpse. Tried: lerping puppets between EntityPosition steps (no gain, dropped).
- God bot: script step `god` (`global.god` "True"). Hunts with probes got Stag/Boar Dead, Boar
  Chase. Still missing: Bear/PolarBear Dead, Bear Flee, PolarBear Sleep, Stag Chase/Attack (needs
  a bear-area god hunt with `--probes data/vector-probes/ai-states.toml`).
- ai7-roam aicmp 141/196 states, 56/71 dests: 28806 chase 33.4 vs 32.1 (was 15 s early: hidden
  puppets now shadow `gen2_state`), 28874/28877 flee at 54.4/56.4 vs 55.3/56.3. 28817 waits for its
  first post-save entry but still enters at −1.0 and its roams end ~1 s early: check `take`'s clock.
- HerdTap marks carry `sense` (SenseComponent tick phase); restore applies it. New live entries
  on the sense tap: ai8-roam (16/41), ai8-roam2 (126/207), ai8-hunt (92/116, 16 differ),
  ai8-herd (117/171) — aicmp state entries ±0.5 s.

## fix-ai7

- Old captures (no `gen2_state`) are back on pins; `live_animals` there = regress WARN and no
  `--accept` (REPLAY.md § Regression set). 4 legacy holders still fail pinned (corpse ragdoll and
  other pin gaps): converting them needs the ragdoll pose or accepts the coordinator approves.
- Fixed: puppet teams (Wolf2 = NPCTeam_Wolf) so deer/boars fear pinned wolves; spent puppet
  tracks follow `gen2_state` poses (`animal::shadow`); `attackOffset` in TargetInRange (bears
  bite at vanilla's range). ai5-roam-warm back to 31.
- `ai7-roam` (repro animals.txt, tap with `other`): `replay aicmp out/regress/ai7-roam/last-*`.
  Left: 28806 (wolf-adjacent bear) chases 15 s early (vanilla Idle at 21.5 → Chase 32.1: a
  target ours sees first; check `other` of vanilla's chase vs ours' sight memory); 28874/28877
  vanilla Flee at 55–56 s ours misses (a predator out of view? shadows only move after the track
  ends); restored roams in 28817 end ~3 s late (restore walk).
- Hunt: `template hunt` (fight.rs) reloads correctly (StartReload → Reload ≥ 2.4 s later); the
  bot still dies to bears (no god mode in rsf-client: `global.god` is a client convar sent in
  ClientReady info — add it to the bot's info for hunts). Captures: out/botfarm/ai7/r*.
- Hunt capture with 3 stag deaths: out/botfarm/ai7/r9 (not pinned: 17 differ on pins; no probes,
  so no Stag `State_Dead` prefab record yet: `up --probes data/vector-probes/ai-states.toml`).
- Vanilla clone (deleted; `cp -a --reflink=always` it again) `…/26139947-ai7`, port 29560, `BOTFARM_REPRO_RUN=ai7`,
  `TAP_BIN=out/tap-bin/ai7`; rsf-client must be built (`-p rsf-client`) and libsteam_api.so copied
  into target/sim (botfarm `stage_steam_lib` looks in target/sim/build, absent with the shared
  build dir).

## Roam destinations (fix-ai6)

Entry `ai6-roam` (repro animals.txt, new tap): aicmp 79/119 vanilla state entries ±0.5 s,
35/39 roam destinations < 1 cm (ai5-roam-warm was 29/163, 0/16). The draws were never the
problem: ours consumed vanilla's tagged `TrySetRoamDestination`/`SampleConnectedPositions` calls
state for state. Causes, all fixed:

1. **Home.** The server took `State_Roam.spawnPosition` from the prefab record (the probed
   oracle animal's spawn near the origin), so every animal was "away from home" and scored
   candidates toward (−50, −40). prefab::load drops it; HerdTap's `gen2_state` now records
   `home` (vanilla's real one, set at the animal's first roam) and restore sets it.
2. **Navmesh.** Vanilla builds the navmesh at boot; ours' `out/nav` one differs enough to move
   `FindDonutPointsInCircle` results. Repro windows now copy the identity's `.navmesh` as
   `window.navmesh` (botfarm `copy_navmesh`), `regress pin` pins it and live runs use it.
3. **Restore of a moving agent.** `warp` resets the path and desired speed, so restored roams
   stood still forever; and jumping to the window's first pose put ours ~1 s ahead. Restore now
   walks the agent over vanilla's recorded frames (`frames` clock) from the entry to the save.
4. **Prefab states missing:** no class had a `Sleep` record, Chicken no `Idle` → those states
   never ended. Merged from a warm-vanilla probe capture (`data/vector-probes/ai-states.toml`,
   `ai-prefab-states <probe.jsonl> data/ai/prefabs-26139947.jsonl`). Still missing: PolarBear
   Sleep, Bear/PolarBear Flee, Boar/Stag Chase/Attack, Dead for bear/boar/stag/polar bear.
5. **Water.** `IsInWater` ignored the ocean (chickens picked points 0.3 m under sea level):
   `TerrainLayers::water_level` = vanilla's `GetWaterLevel` (shared with populate).

Left on ai6-roam: 26105's restored first roam (Chicken, after which it drifts), 27821's 5th roam
(9 m), and Flee/Chase entries (below).

## Flee (fix-ai6, not finished)

Vanilla 26091/27820 (Boar/Stag) were already in `Flee` when the window opened; ours restored them
without a target, so the Flee failed at once. HerdTap now writes `other` = the senses' target at
each entry and restore sets it, but no window was captured with that tap yet (tap-bin
`out/tap-bin/ai6` has it). Next: capture with it (`data/repro/animals.txt`, `hunt.txt`) and
check aicmp's Flee entries; 26072 (vanilla Chase/Attack at 4 s, ours none) is a sight/target gap.
Death clips: `data/repro/hunt.txt` (`template shoot`) killed only chickens: the revolver reload
is rejected (ReloadHack), so one magazine per run. A bear/boar/stag kill needs a better weapon
(give + a template that reloads) or several runs.

## Why live animals wander differently (fix-ai5, superseded in part above)

Tool: live regress runs write `aitrace.jsonl`; `replay aicmp <last-dir>` compares it with the
window's vanilla (AI.md § Trace and mid-life restore). Findings, in order of weight:

1. **Mid-life state.** Vanilla saves no FSM state and a window opens on a running server; ours
   started every animal fresh (`WaitForNavmesh` → `Roam` on the first tick, before the window's
   clock). Old windows hold nothing to restore from. Fixed for new captures: HerdTap
   `gen2_state` (+ snapshot at each `rsf.mark`) → `brain/restore.rs`. On ai5-roam-warm the
   restored animals' Idle/Roam phases now match vanilla to ≤ 0.2 s until they diverge.
2. **Draws.** Old windows' rand.jsonl has no Gen2 sites (RandTap lacked them), so ours drew from
   per-site streams. Fixed for new captures: 7 Gen2 sites, tagged per animal (`ent`), replayed per
   brain scope. Idle/Sleep lengths now equal vanilla's exactly.
3. **Roam destinations still differ** (0/16 matched roams < 1 cm, typically 30–115 m apart) while
   entry times match: the pinned `TrySetRoamDestination` / `SampleConnectedPositions` calls are
   consumed differently (nesting? `outermost` keeps only outer calls of the same site; check
   `SampleConnectedPositions` nested in `TrySetRoamDestination`), or the navmesh differs. Next
   lead: compare ours' randlog per animal with the window's tagged calls for one roam.
4. **Flee from the bot**: vanilla animals flee the player (Flee entries ours lacks) → the sight
   capture with players (goal 2) is the next port check.
5. Roam walks take ±0.5 s longer/shorter than vanilla's (locomotion inputs: frame dts, runtime
   navmesh); minor next to 3.
6. Spawned-in-window animals kept their pins under `rsf.ai.live` (init could not see them):
   fixed (`puppet::release`).

Old entries: the 120 failing live entries cannot improve from 1–2 (their captures lack the
records); a re-trial after this branch is still worth running once (5 and 6 apply).

## Captures

- Own vanilla: clone `/srv/agents/work/rust-builds/26139947-ai5` (delete when done), port 29540,
  `TAP_BIN=out/tap-bin/ai5 BOTFARM_REPRO_RUN=ai5 tools/locked.sh vanilla target/sim/botfarm repro
  up --server-dir <clone> --port 29540`, then `repro run data/repro/animals.txt --reset` twice
  (the first warms the population; a fresh boot has no animals at the save).
- Gotcha: tools/tap-run.sh deploys the previous DLL when `dotnet build` fails (the grep hides the
  error): compile the tap by hand first. Always pass `TAP_BIN` (the default bin is shared).
- Gotcha: patching `BaseEntity.Save` from the tap runs FileStorage's initializer before the
  identity exists (vanilla fails to load its save).
- `ai5-roam` / `ai5-roam-warm` sources (`out/botfarm/ai5/r*`) were overwritten by later runs;
  the regress copies in `out/regress/` are the reference.

## Re-run the life/sight oracles

- Capture (≈4 min, background, needs a free install clone):
  `RSF_PROBE_MAX_MB=3072 SERVER_DIR=<clone> PORT=29460 FRAMES=3200 VEC_OUT=out/vectors/ai/vec
  SYSTEM=ai TAP_BIN=out/tap-bin/ai RSF_TAP_NAV=1 KEEP_NAVMESH=1 tools/locked.sh vanilla sh
  tools/vectors-run.sh`. Lives are deterministic; the start navmesh is not, so replace lives data
  and navmesh together. The sight data (vision.jsonl) stands alone.
- Lives trim: `grep -v` depth-0 `SenseComponent.(CanTarget|ClearTarget)` → probe-f.jsonl →
  `ai-lives probe-f.jsonl data/ai-lives/basic.jsonl`; copy `start.navmesh` to
  `out/nav/ai3c-start-26139947.navmesh`. Sight trim: `ai-vision <probe.jsonl> <dir> 10`.
- Bigmap navmesh: `tools/map-sav.sh` on 2000/2026 → `out/nav/proceduralmap.2000.2026.289.navmesh`.

## Gotchas

- Never hold a whole capture in memory: stream it.
- Probe `state` lands in `pre.nodes[*].v`; prefab fields not in `BasicParams` come from the guard
  record; ai-lives writes records in completion order.
- `OnDied` drops the agent; only Chicken has a captured `State_Dead` (others drop the corpse on
  the tick entering Dead).
- `brain::init` runs before `puppet::init`.
