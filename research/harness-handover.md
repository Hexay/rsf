# Port harness handover (harness3, 2026-11-19)

Design: research/port-harness-design.md (§6 = user decisions). Branch `fix-harness`. Capture side:
research/harness-capture-handover.md. Docs: PROBES.md § Vectors (rsf-server bullet), REPLAY.md §
Selective gate (VECTORS, Vector-Skip), FIX-AGENT-BRIEF (Vector-Skip line).

## State

`tests/vectors.rs`: pass 30, known-fail 5, skip 0 of 35 (shuffle seed 7 agrees).

| fn | pass | known fail | cause |
|---|---|---|---|
| CCTV_RC.SetLookingAtPoint | 2/2 | — | |
| MiningQuarry.EngineSwitch | 5/5 | — | |
| CodeLock.TryUnlock | 3/3 | — | fixed: restored locks had no LockState (`base/lock_save.rs` `load`) |
| BaseCombatEntity.DoRepair | 11/15 | #2 #15 #17 #19 | scenario artifact: `rsf.call fd SetGrade Stone` skips UpdateSkin, live model stays 0; any save load (vanilla's Load(fromDisk) too) recomputes 15. Fix: `rsf.call fd UpdateSkin` after SetGrade in data/scenarios/repair.txt + recapture repair |
| AutoTurret.IdleTick | 9/10 | #1 | 2 ulps in targetAimDir with the real rotation held; forward → native LookRotation/AngleAxis chain not traced |

## Decisions 1 and 2 (tested, not yet run end to end through fixgate)

- `porttags select --vectors <status>`: body edit to SetLookingAtPoint → `VECTORS`; TryLock (no
  vectors) → 20 entries; DoRepair (known fails) → 8 entries.
- `porttags lint`: a new `Door.Load` tag (census 221, no vectors) fails, also with an empty
  reason; passes with `Vector-Skip: Door.Load: <why>`. A new tag the census never saw
  (`CodeLock.Load`) passes.
- Gotcha: any `data/` change outside data/regress selects ALL, so a vectors/known.txt change never
  gets VECTORS.

## Real port fixes found by the harness

`BasePlayer.Command` on a bot sets IsDeveloper|IsAdmin; `CodeLock.Load`/`KeyLock.Load` for restored
locks (regress: inv5-takelock-s7, building-demolish-s1, social2-demolish-s30, combat-kill-s3 better).
Open: `KeyLock.PostServerLoad` owner from parent is not ported.

## Measured

Build of the vectors test binary 150 s free lock, 1400–2000 s queued; test run ≤ 1 s. Turret
recapture (960 frames) ~2 min under the vanilla lock.

## Next

1. Repair scenario fix above + recapture (`SYSTEM=repair FRAMES=… PROBES=data/vector-probes/server/repair.toml
   SERVER_DIR=…/26139947-harnesscap PORT=29440 VEC_OUT=out/vectors/server-repair-vec tools/locked.sh vanilla sh tools/vectors-run.sh`,
   then copy into data/vectors/server/repair/); other systems' tomls gain `transform.rotation` on regeneration.
2. IdleTick #1: probe vanilla's `transform.forward` and LookRotation result for turret 1420.
3. probes-gen: add the ported callees of a fn to its toml so `calls` are non-empty.
4. One fixgate run end to end on a VECTORS diff.
