# fix-subs handover (2026-12-01, devbox2)

## Result
- Tool bug fixed: sendcounts (and firstdiv_wire's window mode, groups_passes) read vanilla's raw tap.jsonl
  wall stamps against report.json's window, which is on warped `Time.time` (run.rs warps every capture
  stamp). Vanilla's window ended 10–25 s early in wall terms → false "vanilla 0" / "ours more" rows. Now
  vanilla's stamps go through `Warp::of_capture(tap)` (warp.rs) first.
- Subscriptions: no divergence. Per conn, cow 24893 (livestock-firstsnap-r1: 78/100/113 both sides) and cow
  12664 (gather8-mutate-live: 25 conns, identical counts per conn) match vanilla exactly once on one clock.
  Lamb 34445's extra conns (ours 10, 11) are its known walk-on (research/ai/livestock.md § Follow).
  Remaining ours-more animal rows (ai12-hunt bear 28866, ai9-bears 26111, ai8-hunt 26204, ai8-herd boar
  26222, ai12-hunt boar 28891) are single-conn AI/death divergences (vanilla destroys/stops the animal), not
  subscriptions. No vanilla-code change made.
- data/replay-sendcount-known.toml rebased from a full run: 34 groups gone (all "ours more": every animal
  EntityPosition/Entities group but bear, boar Entities, hot-air-balloon Entities; scarecrow, corpses, mortar,
  magnet crane, cars, sub, rowboat, sam_static, tree_manager ours-more), 59 remain, 1 new (player RPC
  updateditemcontainer vanilla more, gather8-auto-s6), arrow EntityPosition worst 121→182 (clocks3-loot-w7).
  Rows: 1095 → 875; rows with vanilla 0: 116 → 0.

## Push 2: sendcounts follow-ups (main's items 1–3)
- NPC wear echo (fixed, tools/replay/src/npcs.rs `echo`): vanilla's PlayerInventory EveryoneButLocal sends
  wear to each group subscriber via RpcTarget.Player (PlayerInventory.cs:1102–1116), one tap record per
  conn; the NPC puppet re-sent every record group-wide → N² copies (scientistnpc_junkpile, scarecrow:
  "vanilla 6 ours 12", 24 rows/~20 entries below the gate threshold). Now a non-shared record that
  repeats the previous one (same name/args, < 1 ms, new conn) is not pinned. A/B vs ba76dec29
  (out/subs/ab1): 30 DIFF, 23 entries better (differ −61 total), none worse, B all PASS; draws equal,
  frames/t shift by the dropped puppet events.
- updateditemcontainer vanilla 54/ours 0 (gather8-auto-s6): not a send path. Ours kills sleeping/loading
  player 24035 (report conn 4 #3: hurt 25 type 15 → died while vanilla took no hit; #7 ours wounds; #13
  vanilla wounds, ours already wounded → dies), conn 5 then spawns a new player 34104 where vanilla keeps
  24035; idmap pairs them, so all of 24035's sends count as ours 0. Combat/hit validation, fuzz entry.
- arrow 34308 EntityPosition (clocks3-loot-w7): a resting arrow.prefab world item whose rigidbody vanilla
  wakes in ~1 s bursts (mm-level drift; 14.6, 47.9, 58.2, 72.8, 80.7, 92.6, 99.6 s raw); ours keeps it
  asleep and sends none. Physics (item_physics sleep/wake), not sends.
- forcepositiontoparentoffset (ours more, 9 entries): ours' first extra/different force, then the replayed
  client (vanilla's ticks) never matches ours' endpoint, so ours re-forces every tick (cascade). Firsts:
  NoClip on woodbox_deployed (clocks3-loot-w7 41.0, siege-wire-s4 57.67) and piano (netids-containers-s30
  / wtimers-lootunsaved-s30 60.04) → antihack NoClip false positives near deployables; others
  (alloweditems-workbench-s39 30.17, hackcrate 58.95, tapclock-loottags 73.5) plain too_far with a
  different endpoint. Antihack area; not fixed. Script: scratchpad subs/forces.py <entry> <player id>.
- AI rows (ai12-hunt bear 28866, ai9-bears 26111, ai8-hunt 26204, ai8-herd boar 26222, ai12-hunt boar
  28891): vanilla destroys/stops the animal, ours moves it; one conn each. For fix-gen2fsm.

## Push 3 (fix-subs3): gather8-auto-s6 combat
- Not loading/asleep: vanilla also kills 24035 (conn1 #73, capdiff health). Ours' extra hit lands 1.7 ms
  after a real melee hit; `+rsf.trace` (out/subs/trace-hits3.toml) names `State_AnimalBite.DoDamage`: a
  replay bite pin. tools/replay/src/animals.rs inferred bites from any DirectionalDamage near an animal
  (< 3 m), so a player's Stab/Slash/Heat beside one was replayed twice. Fix: pin only Bite/Blunt
  (`State_AnimalBite.DamageType`, gen2.json). Same bogus pins: sja2-flamepin-s10 (Heat), rotport-canrotate-s36,
  sja3-npcshots-s25 (Slash), social-relationships-s2, vehicles4-helispawn-s27 (Stab). Bites with attacker 0
  (life-climate, life5-tod, livestock-firstsnap-r2, metab-respawn) are another path; untouched.
- social-relationships-s2 differ 231→232 (Regress-Accept; out/subs/ab3/{a,b}/social-relationships-s2):
  vanilla's player 4 (ours 24030) takes one DirectionalDamage per Stab (22.99, 24.40 → hp 6.8, 25.91 →
  wounded hp 8) and later dies to the single Stab at 84.437. The base binary hurts 24030 twice
  per life 21 ms apart (real Stab + bite pin, e.g. 84.416 and 84.437 from the animal at −580.14, 2.75,
  529.9); the fix once, as vanilla. Ours still lands a 4th Stab on the wounded player each life (vanilla
  none) and kills it — pre-existing, open lead. So each ours death moves one Stab later: #61→#63 (24030's
  held items destroyed: the "doimmediatedemolish … destroy pistol_revolver" cause) and the post-death
  `updateditemcontainer(target)` row #181→#186.

## Round 2 (fix-subsorder, fix-childsnap)
- sja2-firespread-s35's "respawn" Effect is BaseHelicopter.OnDied's explosion (attack-helicopter-explosion,
  broadcast). Ours sent it to every Player owner in ECS query order (vehicle/death.rs), so the conn order moved
  with unrelated changes (3,2,1 → 2,3,1 → 1,2,3 on ced4a94cb). Vanilla: GlobalNetworkGroup.subscribers
  (EffectNetwork.cs:25-31). Now `weapons::effects::run_broadcast` (fix-subsorder 951030e2d).
- Subscriber order check without probes: GroupEnter/GroupLeave sends follow AddSubscriber/RemoveSubscriber, so
  the tap rebuilds each group's `subscribers` order (scratchpad subs2/suborder.py `<tap> <ours.jsonl> --perm`
  | `--at <vt> <ot>` | `<group>`). sja2-firespread-s35 on ced4a94cb: 0 groups with the same members in another order.
- Deployables with ServerInit children (computerstation, twitch desk, frames): vanilla's child spawns inside
  the root's ServerInit, groupless (root joins at UpdateNetworkGroup after ServerInit), so its immediate
  snapshot reaches no one and the root's first snapshot carries simpleUID. `children::spawn_with_first_update`
  for the SpawnIOEnt types only (ComputerStation incl. twitch desk, ShutterFrame, FlagTogglePhotoFrame).
  BaseVehicle seats (arcade, card tables, cars, horses, snowmobile) spawn in Spawn after base.Spawn's snapshot
  (BaseVehicle.cs:820): ServerInit-first for them made combat5-flame-s26 32→35 (arcadeuser), out/subs2/ab3.
  Full A/B out/subs2/ab5: 48 entries moved, Entities sends 303 closer / 44 farther (entdiff);
  clocks5-hunt-s1-tt 105→104, gather8-auto-s8 84→83 differ. ElectricOven added (fix-childsnap2,
  out/subs2/ab8: io-devices-s10 4 sends closer, 0 farther).
- The IO child's first send a frame late (`time` + no createdThisFrame) is admission timing, not spawn order:
  over ab5, entries pinning `update_frames_by_user` give 22 identical / 9 `time`-ulps-only first sends; all 35
  createdThisFrame misses are in entries on the phase grid (`update_phases_by_user`), where ours admits the
  viewer a frame after vanilla. Scripts: scratchpad subs2/{firstsnap,sendseq,iotally}.py.
- Car modules (camper/taxi/cockpit) on master differ only in `time` (save-loaded, first send at join): the
  net cache's fill time, not child order.

## Push 4–5 (fix-subs5): junkpile NoClip → pin timing
- Not a collider difference: vanilla's NoClip at junkpile_i 25081 (repro data/repro/junkpile-noclip.txt,
  `rsf.noclipat`) also returns True; ours placed the pile at boot. Window markers without a `uid` (44 entries)
  gave no uid_base, so in-window spawns first seen in a group burst got `at`=null. multi.rs: uid_base falls back
  to the live save's newest uid (bca8f5e75).
- With every in-window pin at first sight, network groups ran short until then (collectables 24321-26487 first
  seen 73.66 s, later uids at 61 s) and UpdateSubscriptions' member-count budgets shifted batches (conn 5 entered
  19 groups at 63.6 vs 18; conn 3 left fb443f10 1 s late → GroupChange instead of 14 destroys, row #104).
  multi_pins::bound_by_later_uids: `at` ≤ any later uid's `at` (uids are spawn-ordered). Sources in
  social-relationships-s2: 300 pins from probe InitEntityLinks (probe_spawns), 512 lowered by the bound, 352 first
  sight; tap/rand have no spawn records.
- Remaining #172 (conn …9689) extra spear hit, byte-identical on master: vanilla rejects 90.282
  (VerifyClientAttack false, HasAttackCooldown true; nextAttackTime 104.367 both sides); ours' Time.time is ahead,
  vanilla's lags wall ~0.25 s over 81.6–84.4 (CalculateCooldownTime rets) and the capture has no ClockTap `tt` to
  warp. Regress-Accept; handed to fix-clocks. Alive-at-start junkpile NoClips elsewhere: vanilla logs them too.
- uid_base fallback also takes the newest uid a vanilla probe record names before the origin (probe_spawns::
  last_uid_before; social-relationships-s2 21468 → 22696). In-window pins now rebase NetIds onto their uid like
  boot pins (populate/pin_spawn.rs): their contents took live-counter ids (84 at frame 598 in combat-bites-s4),
  shifting every later uid (DoPlace 31601 → 31707). Fixed spawns-unsaved-s4, items-woundsave-s40.
- Pushed as fix-subs5 with Regress-Accepts (out/subs/ab8–ab10): relabels where the "body N: quiet in vanilla" line
  no longer fires because uids now match vanilla (world-paint 39446 lock.code, life-seconds-s2 24904,
  corpse-gather/hurt2-helikill 29099); state≠ up from more pairs (fewer missing/extra); ballista-r10 aim sends
  0.2054 s off vanilla in sum vs master 0.2425.
- Proof A/B (out/subs/ab11) caught a reissue: a rebased pin spawned after a later uid gave its contents ids already
  issued (dropmove-holster-s3 crate_food_1 31569's contents reused spear 31574; hang-spread-s29 took 37937 twice,
  shell 37953 → 37952). NetIds::take skips issued ids while rebased and debug-asserts no reissue
  (tests/server/unit/entity_net_ids.rs). Final proof out/subs/ab14; old-vs-new scorer split in scratch subs/score4.txt.
- statediff same-uid pairing (combat3-metabolism-s2 keycards 23014/23035 pinned at vanilla's uids, identical, unpaired:
  the idmap names wire-seen ids only) moved to fix-pairscore, gated on same parent and ≤ 1 m (ungated it paired
  ckpt-hunt-r2's shopkeepers 49214 360 m apart); every changed entry's state≠ drops (out/subs/rescore2.txt).
- fix-subs5 missed the wave on combat3-metabolism-s2 908 > 904: ab12/ab13's "904" was scored by a binary built after
  the pairing edit (build lock queue), and ab14's B carried it too. Engine cause, since the probe base (ab11): oilrig
  crates 23158/23711 spawn at vanilla's ServerInit 4.117 s, not boot, so their loot rolls at another RNG position
  (wrong both sides); keycards 23014/23035 +2 are the scorer gap above. fix-subs6 accepts it.

## Open: MoveItem planner swap (combat-bites-s4 = vehicles-gunpairing capture), for an inventory line
- Vanilla probe.jsonl at 70.741 (player 22934, MoveItem RPC 3041092525): Item.MoveToContainer iTargetPos 11
  (seq 350702) swaps two building planners: ItemModEntity.OnParentChanged kills held 31627 (seq 350689) and
  31836 (seq 350698), then CreateEntity building_planner.entity → InitEntityLinks 32394 (seq 350715) and
  32395 (target slot 5). Held entities sent to conn …2132 at 70.838: 32394, 32395.
- Ours (master and fix-subs5) kills only 31627 and creates one (fix-subs5 32393, master 32661): 31836's item is
  not in the swapped slot in ours' inventory for 22934 (rpc_inventory.rs move: `changed` sees one re-parent).
  Effect: held-entity uids one behind vanilla afterwards (32398/32399 vs 32399/32400); 101.6 s destroy of
  23971's entities to conn …8323 sends 14 vs vanilla 15 (no 32399). Find where 31836's item's slot diverges.

## Round 3 (fix-gridphase): update phase estimate, held out
- Method: a throwaway patch ran each `update_frames_by_user` entry with the frames hidden (admission on the
  phase grid) and logged per step real/ours; tools/replay `phases.rs` dumped each user's send frames. Python
  re-simulates the grid gate (matches the logged one step for step) and scores admissions on the exact frame
  (steps <1 ms apart = one frame). Scripts + patch notes: out/subs2/grid/ (holdout.py, evalall.py).
- Old (peak median − 2 ms): 70.1% of 29010 admissions exact, 6492 a frame EARLY, 1338 late. Sends trail
  the admitting frame by 0–4 ms, so the median sits mid-frame. New (10th percentile of sends within 4 ms of
  the peak, no lag): 77.9%; 14/16 entries better, siege-s4/-s7 −1/−8. Per-10 s-segment oracle ceiling: 83.9%.

## Runs
- Full run: out/subs/full1.log (binary out/subs/bin/replay-fix, run tag last-rf-subs-2388393; 4 entries
  timed out under memory pressure, re-run in out/subs/err4.log, tag last-rf-subs-2558525).
- Sweeps: out/subs/sweep-{old,new}{,4}.json (old = master binary c5fbeddb0 over the same run dirs),
  comparison out/subs/cmp.txt. Scripts (scratchpad subs/): sweep.py, cmp.py, ent.py (per-conn sends of one id).

## Facts (path:range → fact)
- tools/replay/src/run.rs:70–73: every capture stamp (recs, marks, rand, clocks, spawns) is warped; report.json's
  window.start/end are warped vanilla time, ours_origin is ours' clock.
- Facepunch.Network/Network/Networkable.cs:131–377: SwitchGroup → OnSubscriptionChange → UpdateHighPrioritySubscriptions;
  UpdateSubscriptions(removeLimit, addLimit) budgets by group networkable counts (read, not needed: no divergence).
