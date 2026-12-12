# translator line handover

Slot /srv/agents/work/rf-slot-translator; branches emit-<topic>-<n>. Brief: out/coord/v2-line-brief.md.

## Measure
- `tools/emit-census.sh` (background, ~3 min): every census method → out/translator/all (untracked),
  ranked `todo!` constructs → out/translator/blockers.md (tools/emit-blockers.py: sole/any fns, vectors from
  data/vectors + out/autoprobe/vec-{er,near}, census calls).
- `rsre emit <build> --keys <file>` takes census keys (`T::M(sig)`); `RSRE_EMIT_PROGRESS=N` finds a hang.

## State (emit-blockers-1)
- Census 8472 methods: 7926 clean (93.6%), 544 with todo!, 2 rsf-unity-ported.
- Vectored 1285 fns / 11564 vectors: 1256 fns / 11383 vectors already clean. The translator blocks 29 vectored
  fns (181 vectors); the rest of the vector skips are binds (unbound members, pre fields): binds line.
- Fixed: Exprs.cs `IsBool` translated each level of a `||`/`&&` chain to probe it, 2^depth
  (Facepunch.Output.LogHandler, 35 deep, hung the emitter). Now it answers the logic shape from its right
  operand. Committed set: temps renumber only (normalized diff empty). Test: EmitTests deep-or.

## Top blockers (out/translator/blockers.md)
1. unported Unity built-in, 168 fns: Facepunch helpers (Vector3Ex.WithY 29, NormalizeXZ 16, IsNaNOrInfinity 11,
   Mathx.RemapValClamped 11, Direction 9, XZ2D 8, Range 8) and UnityEngine members (Bounds.Contains 10,
   Vector3.ToString 7, Quaternion ctor 4). Plan: Facepunch-managed math helpers emit from IL like any fn;
   UnityEngine members → rsf-unity ports.
2. by-ref argument LdFlda 54 (callee in Assembly-CSharp: field passed by ref).
3. f32 local inlined by the decompiler 24.
4. TryCatch 99 (8 vectors); argument of type Color 35 sites; Vector4 fields.
