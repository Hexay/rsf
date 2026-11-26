# Vector pass drops still on master

The rule is `regressions()` in crates/rsf-server/tests/vectors.rs. A fn has dropped when it loses more passes
than it lost vectors, after excusing its vectors that are not passing now and are listed in known.txt.
It was run over every master merge wave's gate `vectors.json`: 366 waves, 20261120-013300 to 20261126-142916.
"Now" is master 7628d98e5. Regenerate with `tools/vector-drops.py` (its header gives the outcomes command).

## Unexcused drops: none

Every fn's pass count on master today is at or above every earlier master wave, net of removed vectors and
known.txt entries. The gate's baseline check (RSF_VECTORS_BASELINE) would pass on master as it stands.

## Drops accepted through known.txt

These three fns pass fewer vectors than an earlier wave did, and every vector they fail is listed in known.txt.
They are accepted drops, not regressions. Route them if an owner wants the known lines retired.

| fn | before → after (pass/total) | first wave, sha (branch) | failing vectors now, known.txt reason |
|---|---|---|---|
| AutoTurret.TargetScan | 6/24 → 5/24 | 20261120-184258, b6b954b7 (fix-harness9-pin, which regenerated sentry-target vectors) | 19 fail: T5 (TargetScan/SetTarget timers nextShotTime/lastScanTime differ, not traced), T11 (kill-tick SetTarget(null): vanilla keeps nextVisCheck 0), and "call 2: vanilla NPCAutoTurret.Ignore ours none"; data/vectors/server/sentry-target/known.txt |
| BaseCombatEntity.DoRepair | 13/15 → 11/15 | 20261120-040907, 880f842e (fix-vehicles47-pin added #15/#17 to known.txt; same wave: fix-deploy1-pin, fix-events1-pin, fix-npc55-pin) | 4 fail, server-repair#2/#15/#17/#19: `buildingBlock.model` vanilla missing, ours 15. Scenario artifact: `SetGrade Stone` skips UpdateSkin; data/vectors/server/known.txt |
| BaseVehicle.GetLocalVelocityServer | 10/10 → 4/24 | 20261120-071421, 16f84477 (fix-vehicles47-pin regenerated vehicles-base, 14 vectors added; same wave: fix-npc55b-pin) | 20 fail, ret: ours zero. V2: the bench has no rigidbody, so linearVelocity is not probe state; data/vectors/server/vehicles-base/known.txt |

Earlier drops found by the same rule have all recovered on master: NPCNetworking.Tick, BaseVehicleModule.Hurt,
AutoTurret.IdleTick and the BaseVehicle.* fns of 20261120.
