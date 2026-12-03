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
  (roots without prefab-nested children; vehicles: TODO(exact)). alloweditems-bait-s10 33891/33892: send
  pattern now vanilla's; left: the `time` field (cache serialization time). Script: scratchpad
  subs2/{firstsnap,sendseq}.py.
- Car modules (camper/taxi/cockpit) on master differ only in `time` (save-loaded, first send at join): the
  net cache's fill time, not child order.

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
