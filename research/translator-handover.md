# translator line handover

Slot /srv/agents/work/rf-slot-translator; branches emit-<topic>-<n>. Brief: out/coord/v2-line-brief.md.

## Measure
- `tools/emit-census.sh` (background, ~5 min): every census method → out/translator/all (untracked),
  ranked `todo!` constructs → out/translator/blockers.md (tools/emit-blockers.py: sole/any fns, vectors from
  data/vectors + out/autoprobe/vec-{er,near}, census calls).
- `rsre emit <build> --keys <file>` takes census keys (`T::M(sig)`); `RSRE_EMIT_PROGRESS=N` finds a hang,
  `RSRE_EMIT_WHY=<substr>` prints the ILAst + stack behind a todo, `RSRE_ALIAS_DEBUG=1` each by-ref verdict.
- Fast dev loop: out/translator/rsre-dev/ (copy of tools/rsre + emit-check crate) — emit a key subset with
  `--keys`, `cargo check` the subset in rsre-dev/check (its Cargo.toml points at dev copies).
- Swap candidates (mission step 3): out/translator/swap/cand.py over an emit_vectors log (per-fn rows: emit never
  loses a hand pass, never fails, gains vectors), oracle_cand.py over out/oracle/table.tsv.

## Ships
- emit-blockers-1: census + ranking. emit-catch-2..4: f32 locals, helpers, try/catch, Vec4/Color, by-ref
  args (FieldAlias.cs), Unity property compound, params Min/Max; census 7926/8472 → 8243/8500 clean
  (catch-3/4 only re-merged master and regenerated generated/).
- emit-mergegen-2: emit-gen.sh per-worktree run dir; fast gate merges generated/ with
  `merge.emitgen.driver=true` then tools/emit-merge-regen.sh (fails if a second regen differs).
- emit-swap-1: BaseGameMode.TryGetActiveGameMode's hand port deleted, live wrapper (emit/live/getters.rs)
  runs the emitted body: data/vectors hand status fail 2 → pass 2. Clippy: harness.rs needless borrow,
  emit_fuzz.rs collapsible if.

- emit-savechain-1: crates/rsf-server/src/entity/save_chain.rs. A registered `SaveLink` (class, fn) runs
  `save_chain::base` first inside its own `#[hit]`, so the base Save nests under the override as vanilla's
  `base.Save(info)`; the most-derived link runs from its own flat call site, guarded by `save_chain::flat`.
  Batch: BaseCombatEntity, StabilityEntity, Door, IOEntity, ContainerIOEntity, AutoTurret, Telephone,
  LootContainer. Proto writes unchanged (byte-identical saves).

- emit-invsend-1 (payload≠ updateditemcontainer): inventory sends on vanilla's frames. ServerUpdate(0) reads the
  late ToD hour; ItemCmd drop (main/belt) and MoveItem into an open StorageContainer loot send on the next
  InventoryUpdate (vanilla runs no ServerUpdate there; a wear drop's DeferredServerUpdate stays); SendSnapshot
  sends the containers as they stand (no temperature write). Top-20 family entries: 20/20 PASS, payload≠ −173
  (clocks5-hunt-s1-tt 175 → 123, 0 temperature pairs left).

- emit-payload-1 (next families): (1) client_addnewdeathmarker: a pooled MapNote's ResetToPool leaves
  `label = ""` (combat/death_marker.rs); a few vanilla-null pairs stay where vanilla's pool was empty.
  (2) signalfromserverex: replay's npc_hits pinned fireball Heat DirectionalDamage as an NPC's hit (PointStart is
  the ball, within 3 m of an NPC), so every fireball hit landed twice (pinned, then ours) and flinches doubled.
  Heat is never pinned now (tools/replay/src/npc_hits.rs). sja2-firespread-s35 differ 136 → 57, payload≠
  122 → 70; flamepin-s10 differ 79 → 76 (accepted: the hurt-line cause keys moved).
  emit-payload-2: pinned NPC Bullet hits had PointEnd zero, so flinch's rear test aimed at the world origin;
  now the body's CenterPoint (vanilla: the trace's hit.point; a Slash keeps zero, as ServerUse_Strike's ctor).
  antihack3-utf8tp-s8 payload≠ 70 → 48. forceviewanglesto: replay's spawn yaw came from an f32 atan2 of
  vanilla's ForceViewAnglesTo forward, an ulp off on re-send; plan.rs `yaw_of_forward` picks the f32 yaw that
  reproduces the bits. Left: per-action pairing shifts behind an earlier respawn divergence (combat6-fire-s28),
  fallback-yaw ulps (combat-kill-s3), Slash flinches on view-angle timing (physics-corpse-settle).
  Oracle-row fails (binds-handover): none is a port bug. GetSpeed ×3: the row's save has Reserved7 (0x8100),
  which ours loads and the mono-oracle ignores; the hand port is 1 ulp off (rotate/dot variants tried, no match).
  IsWounded ×2: ScientistNPC playerFlags (no Player component, unmodelled). CCTV skipMoveUpdate ×2: the oracle
  mutates the prefab constant rcControls, which ours reads from the prefab.
  Run-to-run ±1 flakes (flamepin-s10): replay finish() remap order, gate-settle-order fixes it.
  Tracked (owner exactness): gather8-auto-s6 (sethostilelength +3..7 ms, in-frame realtime),
  deaths3-prevlives-s3 (onrespawninformation secondsAlive/metersWalked), combat-kill-s3 (updateitem egg spoil
  dataFloat; uid pairs).

## Payload≠ method (out/translator/payload/)
- firstdiff.py <rpc> <logs>: first differing proto field path per pair; mask.py: pairs equal once uids/temperature
  are masked; tempclass.py: temperature pairs as tick shift / delta-0 caller / other player's grid.
- Pair bytes need a local env-gated eprintln in tools/replay/src/payload.rs first_diff (not committed; gate's file).
- Tracked: data/tracked/social-relationships-s2.toml (no-frame ToD head start, capture-limited),
  clocks5-hunt-s1-tt.toml (relationships timeSinceSeen +3.3 ms realtime, exactness).
- After gate-payload-pair (13ec97a21) the updateditemcontainer top-20 is 19/20 PASS; thrown-rhib-s2 155>154 fails on
  the main checkout's binary too (base, not ours).
- vector-check's rsf-io emit_vectors fails under remote-build (out/emit/rsf-io/traits.rs not on buildbox).

## Save chain rule
- Convert another of the ~190 flat Save parts only when a vector or oracle row needs its callee shape
  (a `call N: vanilla <Base>.Save ours none` fail). Proto output is already byte-identical; the rest is call
  shape only. To convert: add `save_chain::base(.., "<Class>")` first, an `inventory::submit! { SaveLink }`,
  and guard the base class's flat site with `save_chain::flat`. Mind field-write order across moved parts.
- Players are excluded (`save_player` owns BasePlayer's chain).

## Step 3 findings (emit_vectors over data/vectors, master 7dfb93bf8)
- Emit passes no vector the hand port fails or skips except TryGetActiveGameMode (out/translator/swap/ev-base.log:
  emit-only 0 +2 via registry, emit-covers 0).
- Oracle (emit PASS, hand SKIP with a non-unported reason, not proven): BoatBuildingStation.ClearCooldown,
  JunkPile.get_DespawnIfAnyLootTaken, Sail.ResetFlags, SpiderWeb.Fresh. Their hand ports are pure state fns
  (`&mut StationState`, `JunkKind`, `&mut i32` flags) called by other pure ports with no world/entity; a swap
  means rewiring the caller chain, per fn. Not done.
- The binds line's 18 newly running hand fails: emit doesn't pass them either. CargoPlane.ServerInit ×14:
  the emitted body is `base.ServerInit(); Initialize()`, unbound on the base call (binds), and Initialize is
  the hand port, so the fail (`baseEntity.pos.x` from per-site RNG streams vs the vector's Random state) stays
  either way: a hand/RNG fix. BaseNetworkable.OnChildAdded: emit fails the same vectors (transform.hasChanged).
- vec-er/near (out/binds/after5-emitv.log): 151 fns where emit covers hand skips, all hand "signature"/"no this"/
  "not ported" invoker gaps; rsf-ai/rsf-npc/rsf-vehicle ones can't call rsf-server's emitted bodies.

## Top blockers (dev census; out/translator/blockers.md)
1. by-ref argument LdFlda 35 fns (4 vectored / 28 vectors: BaseNavigator.SetDestination 13,
   ElectricBattery.GetDrain 10, TrainSignal.ServerInit 3). All fail FieldAlias on a delegate reached far
   down the call graph. Tried and dropped: reverse closure from the field's namers (136k methods). Next:
   generic-instantiation-aware walk, or per-signature delegate targets.
2. unported Unity built-ins 63 fns / 6 vectors: Vector3.ToString 13, Bounds.Contains 10 (native),
   Bounds.SqrDistance (native, Door.ReparentDisabledExplosives 6 vectors), Quaternion ctor 4,
   Mathf.NextPowerOfTwo 4, Matrix4x4 members. Native ones need an oracle-checked rsf-unity port.
3. YieldReturn 27 (SaveRestore.Save 4 vectors); LdLoca game-struct property compound
   (HarborCraneContainerPickup.ReplenishContainers 4 vectors).

## Next
- Per ship: `VECTOR_CHECK_EMIT=1 tools/vector-check.sh <out>` on a clean HEAD, then
  `cargo run -q --release -p porttags -- progress --rev HEAD` (verified line). Baseline 563 at 08a60b852.
- Retry the CargoPlane.Initialize stepdiff after oracle-batch-2 lands (TerrainMeta Burst cctor stubbed).
- Hand-fail groups (out/translator/swap/hand-fails-master.tsv): 43 missing/unmodelled fields (capture/binds),
  23 call-trace diffs, 14 time-ulps (exactness line's save-time item, not ours).
- Equal-case swaps are parked: they don't move verified.
- Then the blockers above.
