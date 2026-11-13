# gatherfarm handover (2026-11-13, seventh pass: fix-gatherfarm5)

Branch `fix-gatherfarm4` (worktree /srv/agents/work/rf-gatherfarm2, off fix-gatherfarm3 f59d379c +
origin/master b48082af). Earlier passes: survey charges (fix-gatherfarm3), deployed quarries
(fix-gatherfarm2), splash/worm/grub/teas/BetterGenes/static quarries (fix-gatherfarm) — git log,
GATHER.md, FARMING.md.

## Done

| Item | Status | Evidence |
|---|---|---|
| Join-tick / `rpc updatemodifiers(own)` allow | reverted (Open 1): allow kept, admission as master | v1–v4 in git history (b9a2ce46, f2afd74f, dec2415f). |
| Quarry repro tooling | `clear`, `beside`, `spawn … x z`, socket stand-off 9.5 m | `crates/rsf-client/src/bot/script_ent.rs`, REPRO.md § Scripts, `data/repro/quarry.txt`. |
| Deployed ownership, eulerAngles | `BaseCombatEntity.OnDeployed` ItemOwnership share; `to_euler` MakePositive | `entity::held_owner::take_deployed_ownership`, `spawn::quat`; seen in the quarry repro's end state. |
| AntiHackPadding | seat padding, then the per-type overrides (Open 5) | `entity::bounds::antihack_padding`; fix-gatherfarm5. |

## Diagnosis: the 0.09 s "clock offset" was not a clock offset

The report's per-action times count from each side's FinishLoading. Vanilla's FinishLoading goes
out ~0.1 s of realtime into the join frame (the Ready's handling, then the update's group
messages and snapshot, then EnterGame), while `Time.time` stays at the frame start; ours sends it
in the Ready's own step. On the shared (pins') clock the first action lines up (ai5-roam: 0.124 s
after ours' FL = vanilla's frame start + 0.125). What differs is `lastPlayerTick`
(`BasePlayer.GatherPlayersToUpdate`, realtime): vanilla's grid after a join counts from the
update's realtime R0, so the next update (modifiers' first send) is the first send-grid point past
R0 + `serverTickInterval`. R0 = the first group/snapshot send before the FinishLoading
(`modifier_sends::update_start`), NOT the FinishLoading itself (livestock-herd: R0 .7393, FL
.7629, modifiers .8193 — counting from FL put it a period late).

## Open

1. **Join rephase: reverted** (code = master's, `rpc updatemodifiers(own)` allow kept). Versions:
   - v1 (R0 = FinishLoading, applied in `gather_players_to_update` whenever RECEIVING_SNAPSHOT):
     full set ran, ai5-roam passed (state 51→50), ~95 entries worse by 1–6 differ in the join
     phase (ours' modifiers a period late).
   - v2 (R0 = update start): ai5-roam and livestock-herd pass; misc15-familiarity, mutate-r2/r5,
     loot-countdown still worse, also with the allow restored. Cause seen in misc15: ours'
     EnterGame came 0.49 s after its Ready (it had come at once): the pinned R0 pushed the
     schedule of an admission that did not enter the game.
   - v3 (f2afd74f): rephase only after `enter_game_of` actually entered. Those 6 entries pass
     without the allow (ai5-roam state 51→50), but the full set: 25 fail without the allow, 14
     with it (master binary passes all 14), each by 1–2. ids2-dropzero: a dead joiner enters
     twice (PlayerInit, then the respawn); rephasing after the first pushed the respawn's
     EnterGame 0.32 s after the Ready (master 0.19, vanilla ~0.13).
   - v4 (dec2415f): rephase only an alive entry. Fixes ids2-dropzero, deaths4-sleeperwound-s23,
     inv3-corpseuids-s8; 11 still worse with the allow (frames-siege-r2, dropmove-holster-s3,
     clans-results-s33, combat-bites-s4 / vehicles-gunpairing, inv4-partialname-s28,
     itemphys-poses-s40, metab-lifestory-s3, shapes-modules-s17, world-paint, sja3-npcshots-s25).
     world-paint: the later first update moves out of the unscored join phase into action #12
     and shows an extra `spawn lamb`. Cause fixed (7d6b1fc9): a replay animal/NPC pin whose
     first track step falls in a joiner's Ready..FinishLoading started hidden, so ~40 animals and
     NPCs were missing from the first joiner's snapshot (`multi_pins::start_at_join`). Each other
     move needs its own evidence before a Regress-Accept; not done.
   Next, if resumed: per failing entry, check whether the newly scored key is a pre-existing
   join-snapshot/subscription mismatch (vanilla's packets before #1 in tap.jsonl), fix those
   first, then reapply v4.
2. **Quarry repro: pinned** as `quarry-run` (repro-gf4 r5). Its last two diffs, explained, not fixed:
   - `rot.y` 90.00001 vs 90: `building::geom::euler_angles` is `spawn::quat::to_euler`, not
     Unity's native eulerAngles. Switching to `math::unity::euler_angles` makes it exact (test
     input: female socket q (-2.1855694e-8,0,0,1), LookRotation(+x)) but moves BallistaGun /
     mortar aim probes by 1–3 ulps in 7 entries (hang-spread-s29 1974→2809: mortar gun 38018's
     ClampPitch). Adding `StoredRotation::new(rot)` at `spawn_construction` (patch idea: insert it
     beside `PlacedRotation`, networked angles = its euler) improves state≠ in 10 entries and
     passes combat-bites/vehicles-gunpairing, but hang-spread, drops-backpack, deaths-npchits,
     netgroup-anchorflip, netids-spawnpins stay worse on probes≠. Vanilla's transform holds
     `placement.rotation` (Construction.UpdatePlacement), so the next step is the mortar/ballista
     child's root path (`vehicle/ballista` `PlacedRotation` vs the parent's `rotation_of`).
   - Output item UID 32880 vs 32897: vanilla spawned scene-SpawnGroup loot out of the bot's view
     (unsaved: `BlockSpawnedEntitySaving`); ours has no spawn-group data for bigmap 2000/2026.
     Reserving the pins' `clocks.loot` ids past `uid_base` (768689af's parent, dropped) fixed it
     but made 9 entries worse: it also reserved pair-less records and containers ours spawns.
   The repro (repro-gf4 r4/r5: places, fuels, starts, two cycles, stops; 0–1/30
   differ). The crater spawns on the finder's cell (`spawn survey_crater 0 -260 490`), the bot
   9.2 m off; `beside FuelStorage` / `beside EngineSwitch` teleport next to the children (3 m and
   9.5 m up the quarry; walking runs into it, and standing at the child's height inside the body
   is an InsideTerrain kick). End-state fixes it showed: ownership (`take_deployed_ownership`),
   `rot.x` −2.5e-6 vs 360 (`spawn::quat::to_euler` now uses Unity's MakePositive). Left:
   `rot.y` 90.00001 vs 90.0 (1 ulp, socket rotation math); output item UID (vanilla spawned
   animals in between: uid counter, not the quarry); r5's one differ is a `killplayer`
   backpack entering view. Not pinned as a regress entry yet (`task regress:pin -- out/botfarm/repro-gf4/r5 quarry-run`).
   History of the placement refusals (all vanilla's, ours agreed):
   "Blocked by Tree" (-130,-530), "Cannot build this close to Water Treatment Plant" (230,-20:
   228 m away — large monuments block ~300 m), `error_notstableenough` = the 15 m SphereCheck
   hitting Prevent Movement (layer 28) rock colliders (-620,470; ours' debug line
   `rsf_server::building` "SphereCheck … failed" names them), "Blocked by Frog/Ore" (fixed by
   `clear 22` after the crater spawn), "Blocked by Player rsfbot0" (the bot inside the quarry's
   DeployVolumeOBB, ±10×8 m: crater now spawned 9.2 m ahead). (-260,490), the one bigmap cell
   the offline finder passes (terrain, topology, monument radii, no layer 21/28/29 static within
   18 m; scratch tool, not checked in: rsf-map + rsf-physics `PhysicsWorld::from_map` +
   `ColliderLibrary::load(colliders5.bin)` + `overlap`), still `error_notstableenough` (r13):
   the crater lands 9.2 m off in a random direction, outside the checked sphere. Next: check
   the crater's own spot (finder at the crater, then `teleport` 9.2 m away facing it, `spawn`
   with a fixed direction), or relax to any spot the finder passes for both. Own vanilla (down
   now): `BOTFARM_REPRO_RUN=repro-gf4 botfarm repro up --server-dir …/26139947-gf2 --port 29460`.
   The `rsf_server::building` debug line in `socket_mod_overlap::sphere_check` names the
   colliders a SphereCheck hit.
3. Side findings from the repro windows (not mine to fix): `clear`'s `entid kill` of a
   `beehive.natural` destroys it in vanilla, not in ours (r11 #36); a respawn after `--reset` sends
   extra `destroy(other)` in ours (r3 #2).
5. **AntiHackPadding** (gathering research #14): ours lacks vanilla's overrides (SurveyCrater
   and BaseNPC2 2, PlayerCorpse 0.9, NaturalBeehive and DoorCloser 1, ServerGib 3, Shield 0.75
   or 3 for a bot's, Chandelier length + 0.25) and a mounted player's = its seat's
   (BasePlayer.cs:16812). Split: the seat padding landed alone (93d21eb8). The per-type
   overrides are vanilla-correct (livestock chicken melee hits now pass as in vanilla) but
   expose ordered `LookupEffect` draw misalignment (`Random.Range` per particle/decal, consumed
   in call order from the pins' draws) behind pre-existing divergences:
   - decay-vehicles-s20: melee gathers on a `player_corpse` (0.9) at +56.944/+85.049 now pass
     (were MeleeHack 0.1007/0.1159 m > 0.1) and draw at vanilla's times (+56.944's state is
     vanilla's call 2 exactly). Ours' extra car `PlayerHurtFrontTrigger` hit at #124 (+68.812)
     was already drawing on master, hidden because the gather draw was missing. Now it shifts
     every later call by one, so flesh decals flip entry↔exit.
   - sja2-flamepin-s10: the corpse hit at +57.903 (was 0.287 m > 0.1) lands on vanilla's draw
     time (11/11 calls). The pairs from +80.8 are still off vanilla's times (minigun/wolf hits
     at #98–#101).
   (`replay randdiff <entry>/rand.jsonl <last-dir>` for both runs.) The bullet flesh effects did
   not vanish: the shifted draws gave them other names. Both entries are accepted with this
   evidence; the full set otherwise passes, about 35 entries better (ai8-hunt differ 16→9,
   ai9-bears 34→28). Left: Chandelier (length + 0.25) and a bot's Shield (3).
6. **Farm draws under a lockstep census (not done).** `farming::with_farm` lends one stream,
   SITE "GrowableEntity", for the whole batch (`rand::take`/`put`). Under `+rsf.detfill`,
   `shared::seek` looks that key up on every call. No census key has that form (they are
   `Type.Method`, e.g. `GrowableGenes.GenerateRandom`), so by reading the code each farm call
   with a Shared stream adds one `Shared::unmatched` entry. This is not measured yet:
   out/det/farming2-vanilla has no `det-rand.jsonl`. Next: rerun the farming scenario on vanilla
   with `RSF_DET_RANDLOG=1` (`tools/determinism-run.sh`, `RSF_SCENARIO=data/scenarios/farming.txt`),
   then run ours with `+rsf.detfill` and count `fill: no GrowableEntity` (debug target
   `lockstep`). If they show up, rsf-farm's `Env` needs per-call draw keys (vanilla's
   GrowableEntity/GrowableGenes methods) in place of the lent stream. The nested
   `X+Y.RunJob` strings in rsf-farm/rsf-deploy are vector `fn` keys, not draw sites: do not
   rename them.
4. Unchanged: softcore `gather_rate` untested; sprinklers wait on the fluid IO network; dq1's
   same-frame invoke-vs-scenario tick.

## Merge notes

- Truth: none. No pin changes (the `enter_games_by_user` key went with the revert).
- fixgate's PKGS does not test rsf-deploy; run `cargo test -p rsf-deploy` too.
