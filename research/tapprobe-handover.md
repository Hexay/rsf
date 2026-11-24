# fix-tapprobe handover (round 8, capture tooling)

Worktree /srv/agents/work/rf-tapprobe (branch fix-tapprobe), base worktree (detached, for bench A/B)
/srv/agents/work/rf-tapprobe-base, clone /srv/agents/work/rust-builds/26139947-tapprobe, k=27
(port 29640), own tap build out/tapprobe/tap-bin (`TAP_BIN`), scratch out/tapprobe/, repro state
out/botfarm/repro-tapprobe (`BOTFARM_REPRO_RUN=repro-tapprobe`). The worktree's target/sim needs
libsteam_api.so copied from the main checkout's target/sim (botfarm's stage_steam_lib looks in
target/sim/build, which the shared cargo build dir doesn't have).

## Pushed

1. 443b8c1aa SaveInfo + msg probes (landed). Tap `ProbeSave.cs`; rsf-vectors `Vector::msg`,
   `save_info`, `save_viewer`, `Observed::msg`, `check::compare_msg`; bench `vector/save_arg.rs`.
   Vectors data/vectors/server/npc-networking-net (12, botfarm r1). With a temp tag on
   npc/networking.rs `save`: 15/15 pass; negative control fails. fix-livestock claims it.
   A/B 7 entries 65/65 same; full bench vs base identical per vector.
2. 85e916f58 OwnerOf for EntityComponent<T> (`ProbeTargets.BaseEntityOf`). Filtered Tick
   (`when prefab=cow`): 0 records (old tap, r2) → 2640 on the 6 cows (r5).
3. 009a1b58e replay drops vector `skip` records (`probes::load`). A/B 65/65 same.

## In progress

- Item 3, 7e07fc972: RSF_PROBE_MAX_MB per window (reset in `Rearm` → `NewWindow`),
  RSF_PROBE_HARD_MB per process (default 8192). Baseline (old tap, MAX_MB=16): r3 filled 16 MB, r4's
  re-armed SaveComponent wrote 0 bytes (2.18 M dropped). Session C (MAX 16 / HARD 40; up window +
  r6 heavy, r7 save, r8 heavy, r9 heavy): r6 16 MB (process 32), r7 2.48 MB / 483 recs, r8 5.9 MB
  to the 40 MB ceiling, r9 0. Each slice's replay reached its report (r6: 116 k skip records).
- Item 4 coded, set aside: out/tapprobe/item4.patch + item4-new/ (LivestockTap.cs,
  clock_ticks/livestock.rs, clock_ticks/tod.rs = tod helpers moved out to stay under 300 lines).

## Queue

4. At each rsf.mark, a rand.jsonl ClockTap line per LivestockAnimal (dead too):
   `{"t","tt","clock":"livestock_cond","label","ent","unsent":<u32 f32 bits>,"decay":<bool>}`;
   reader = `#[serde(default)] pub livestock_cond: HashMap<u64,(u32,bool)>` on ClockPins
   (crates/rsf-server/src/clocks/pins.rs), filled by tools/replay clock_ticks from the from_mark's
   lines only (agreed with fix-livestock a9f46a7889578c87a; consumer livestock/condition.rs).
   conditionUnsentHealth: LivestockAnimal.cs:236/1552/1586 (unsaved). DecayStarted IS saved
   (SaveFamiliarity :2176, Load ORs :2197): cross-check only. Then recapture
   combat4-hurtparent-s16 and one herd entry as NEW entries; byte A/B identical on existing.
5. SenseComponent memory (fix-gen2fsm a50514bdab7c58461): the tap records `players`/`attackers`
   as null; every vector with a Target pre skips (GetEyeTransform ×3 incl. Wolf2, NPCNetworking.Tick
   #4784). Memory = `entitiesWeAreAwareOf` Dictionary<BaseEntity, VisibilityStatus>
   (SenseComponent.cs:339; VisibilityStatus :27-80: clarity, timeVisible…, lastKnownPosition,
   predictedPosition) + `recentAttackers` Dictionary<BaseEntity,double> (:341). FindLKP :586.
   Encode refs + per-entry fields; bench rebuilds; tell fix-gen2fsm + fix-livestock what runs.

## Findings

- A killed rustc can leave a librsf_server rlib with undefined `anon.*.llvm` symbols: the next test
  link fails. `cargo clean -q -p rsf-server --profile sim` fixes it.
- The viewer's (forConnection player's) save moves between pre/post snapshots (loadingTimeout reads
  realtime) and the bench's rebuilt live player differs (playerFlags): never compared.

## Files read

- out/decomp/26139947/src/Assembly-CSharp/NPCNetworking.cs:56-64 — SaveComponent writes
  npcTargetState only when `isServer && !info.forDisk`.
- BaseNetworkable.cs:26-74 — SaveInfo {msg, forDisk, forTransfer, forConnection, cachedTime}.
- BaseEntity.cs:4942-4963 — ownerInfo reads `info.forConnection.userid`; components' SaveComponent last.
- EntityComponent.cs — `baseEntity` = `gameObject.ToBaseEntity() as T`, cached lazily.
- Rust.Ai.Gen2/LivestockAnimal.cs:4062-4105 — Save(forDisk) writes livestockAnimal incl. familiarity.
- tools/botfarm/src/replay.rs:41-76 — the window's replay command.
- tools/replay/src/probes.rs:11-75 — probe Rec + load.
