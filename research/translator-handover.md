# translator line handover

Slot /srv/agents/work/rf-slot-translator; branches emit-<topic>-<n>. Brief: out/coord/v2-line-brief.md.

## Measure
- `tools/emit-census.sh` (background, ~5 min): every census method → out/translator/all (untracked),
  ranked `todo!` constructs → out/translator/blockers.md (tools/emit-blockers.py: sole/any fns, vectors from
  data/vectors + out/autoprobe/vec-{er,near}, census calls).
- `rsre emit <build> --keys <file>` takes census keys (`T::M(sig)`); `RSRE_EMIT_PROGRESS=N` finds a hang,
  `RSRE_EMIT_WHY=<substr>` prints the ILAst + stack behind a todo, `RSRE_ALIAS_DEBUG=1` each by-ref verdict.
- Fast dev loop: out/translator/rsre-dev/ (copy of tools/rsre + emit-check crate) — emit a key subset with
  `--keys`, `cargo check` the subset in rsre-dev/check (its Cargo.toml points at dev copies). Port to the slot
  by copying the files you changed.

## Ships
- emit-blockers-1 (9f5b71a33): census + ranking; IsBool deep-`||` hang. Census 7926/8472 clean.
- emit-catch-2: census 8243/8500 clean (97.0%; 28 helper fns now in the census). Vectored clean
  1256 → 1276 fns, 11383 → 11518 vectors. Committed set todo! 38 → 12. emit_vectors emitted-body
  passes 1183 → 1187 (BasePlayer.UpdateEstimatedVelocity 0 → 4), no fn lost one (out/translator/ev-sum.py).
  - f32 locals the decompiler inlines: `conv.r4` wrap before the transforms (IlAstLoader, FloatLocals).
  - Facepunch math helpers (Vector3Ex, Mathx) emitted and called directly (Unity.cs IsHelper/HelperCall).
  - try/catch → `rsf_emit::rt::try_` + type test on `vanilla throws: T` (Scopes.cs); `throw;` re-panics.
  - Vector4/Color as rsf-unity values (unity/color.rs, `mul_v4` now takes Vec4); Bounds.set_min/max ports.
  - By-ref args: ordered copies (WithCopies), temporaries always copyable; FieldAlias.cs proves a
    main-assembly callee can't reach the field (forward IL walk; a delegate fails it).
  - Named-argument temps typed by their stores; `if` typed when both arms agree (implicit Vec3→Ref).
  - Compound assignment to a Unity property (`b.min += d`); `Mathf.Min/Max(params T[])` loop.
  - Translator.cs split: Locals.cs.

- emit-catch-3/4: emit-catch-2 merged onto master after binds-handles-1, then binds-handles-2, with generated/
  regenerated each time (both collided on generated/; mergegen ends that).
- emit-mergegen-2 (mergegen-1 never pushed): tools/emit-gen.sh runs in out/emit/gen-<worktree>/ (mktemp tmp, own log and report). The
  shared out/emit/gen-tmp had let two slots' regens clobber each other. The fast gate merges with
  `merge.emitgen.driver=true` (.gitattributes), then runs tools/emit-merge-regen.sh. I tested it by replaying the
  emit-catch-2 × binds-handles-1 conflict: the output was identical to emit-catch-3.

## Top blockers now (dev census)
1. by-ref argument LdFlda 35 fns (4 vectored / 28 vectors: BaseNavigator.SetDestination 13,
   ElectricBattery.GetDrain 10, TrainSignal.ServerInit 3). All fail FieldAlias on a delegate reached far
   down the call graph. Tried and dropped: reverse closure from the field's namers — any delegate target in
   it pulls every invoker in (136k methods). Next idea: generic-instantiation-aware walk, or per-signature
   delegate targets.
2. unported Unity built-ins 63 fns / 6 vectors: Vector3.ToString 13, Bounds.Contains 10 (native),
   Bounds.SqrDistance (native, Door.ReparentDisabledExplosives 6 vectors), Quaternion ctor 4,
   Mathf.NextPowerOfTwo 4, Matrix4x4 members. Native ones need an oracle-checked rsf-unity port.
3. YieldReturn 27 (SaveRestore.Save 4 vectors); LdLoca: game-struct property compound
   (HarborCraneContainerPickup.ReplenishContainers 4 vectors) — needs a struct-setter-returns-value member.

## Next
- Mission step 3 (swap emitted bodies in where emit ≥ hand on the same vectors, delete the hand port):
  run emit_vectors (research/emit/CORE.md), pick fns with emit passes ≥ hand passes and no EMIT-FAIL.
- Binds gaps: most vector skips of clean emitted fns are unbound members (binds line), not the translator.
