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
- After oracle-verified-1 lands: merge master, `VECTOR_CHECK_EMIT=1 tools/vector-check.sh`, quote progress's
  verified line.
- Equal-case swaps (emit passes every vector the hand port does, rsf-server, not on the hand-port list) are
  mission step 3 proper; ev-base.log rows with hand-only 0 and neither 0.
