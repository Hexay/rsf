# translator line handover

Slot /srv/agents/work/rf-slot-translator; branches emit-<topic>-<n>. Brief: out/coord/v2-line-brief.md.

## Build window 2026-12-13..16 (out/coord/porting-workflow-v3.md): the board
Ship order: vec-evidence-2 (this branch; -1 hit a merge conflict at the gate), board-1 (slot rf-slot-translator-board; docs/net/BOARD.md there), emit-skips-1.

- **emit-payload-3** (1d794ab70), parked: emit-payload-1 without the MapNote label (exactness line's: vanilla's label is "" only
  on a reused pooled note). Not replayed. `out/translator/ab6/run.sh nolabel 1d794ab70 2` replays the 6 entries that
  failed payload-1; base def3e5478 payload≠ (2 runs, same): deaths3-prevlives-s3 146, cmds-terrainkill-s3 74,
  occlseen-hunt-s3 30, mutate-r4-tt 8, mutate-r6-tt 9; sja2-flamepin-s10 91. Ship if none is worse.
- **vec-evidence-1**: the verified metric's rules (docs/oracle/BATCH.md § Proof): a value-returning fn's vector without
  its return, or with only a save change the fn didn't write, proves nothing; a failing recorded vector outranks an
  oracle pass; `porttags progress` prints old and new counts, the fns each rule drops, and the funnel. At
  1ca2a0f19: 603 → 553 (8 by a failing vector, 7 by a missing return, 35 save-only; `out/translator/vc-ev1.progress`).
- **board-1**: the vector board (docs/net/BOARD.md), the one-outcome and constant-body rules in `porttags progress`
  (`rsf_vectors::evidence::returns`, data/vectors/outcomes.tsv), data/vectors/untrusted.tsv. Runs in this slot's
  out/board/: `full2` = every hand-written harness with rsf-invoke at 39f45f975; its `fails.tsv` (marked port, bench,
  capture, open: out/translator/fails-list.py) and `binds.tsv` (binds-list.py). Owed: a "not in this run's harnesses"
  answer for one-harness runs (fn-check, tools/fn-check.sh).
- **emit-skips-1** (e487c8a1d): loaders stop skipping vectors whose unrecorded state the fn doesn't read (powergrid,
  destroyed id-less nodes, NPCAutoTurret/InvisibleVendingMachine, icon slots, prefab oven, id-less marker, growable
  planter, fridge restore, hasChanged), and `RSF_VECTORS_TAMPER` (PROBES.md § Vectors). rsf-io, rsf-deploy, rsf-farm:
  0 fail, all 4,643 passing vectors can fail; the 332 powergrid ones pass with the flag injected either way. Not done:
  the rsf-server part is not compiled, tampered or linted; the verified gain is not measured
  (`out/translator/skips-check.sh`). 27 powergrid GetPassthroughAmount vectors lack their return (side effects only).
- Then: 4 oracle-proven fns with an unexplained failing vector (HasFlag, get_PositionTickRate: known.txt says not
  triaged; MarkHostileFor: unHostileTime 1 ulp low, read the IL's float/double order and tell the exactness line;
  TryAddTreeAddition: treeAdditionPrefab not settable, binds); a recorded null return loads as absent and is never
  compared (format.rs `ret`: own branch, report new fails, don't re-baseline); tampers for rsf-server, vehicle, npc
  and emitted bodies. Always-false bools for the oracle line: out/translator/needs-true-case.tsv.
- Census → live funnel of emitted bodies: out/translator/emitfunnel.py, emitfunnel2.py (existing outputs, no builds).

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

## Payload≠ method (out/translator/payload/)
- firstdiff.py <rpc> <logs>: first differing proto field path per pair; mask.py: pairs equal once uids/temperature
  are masked; tempclass.py: temperature pairs as tick shift / delta-0 caller / other player's grid.
- Pair bytes need a local env-gated eprintln in tools/replay/src/payload.rs first_diff (not committed; gate's file).
- Tracked: data/tracked/social-relationships-s2.toml (no-frame ToD head start, capture-limited),
  clocks5-hunt-s1-tt.toml (relationships timeSinceSeen +3.3 ms realtime, exactness). Uid first diffs = mis-pairing:
  re-measure after gate-payload-pair.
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
  `cargo run -q --release -p porttags -- progress --rev HEAD` (verified line). Baseline 553 at 1ca2a0f19 (new rules), and at 2d919f814 (with master 298709daf).
- Retry the CargoPlane.Initialize stepdiff after oracle-batch-2 lands (TerrainMeta Burst cctor stubbed).
- Hand-fail groups (out/translator/swap/hand-fails-master.tsv): 43 missing/unmodelled fields (capture/binds),
  23 call-trace diffs, 14 time-ulps (exactness line's save-time item, not ours).
- Equal-case swaps are parked: they don't move verified.
- Then the blockers above.
