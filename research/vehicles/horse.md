# Vehicles: horse legs

Index: research/vehicles-handover.md. Horse items, breeds and FSM gaps: research/vehicles/early-passes.md, VEHICLES-FAMILIES.md § Horses.

- `crates/rsf-vehicle/src/legs/`: RidableHorse's `serverLegsAnimator` (FIMSpace LegsAnimator + FimpIK_Limb), unwired.
  Config from crates/rsf-vehicle/data/ridablehorse.json (truth `legs.json`). `task port:queue -- FIMSpace.FProceduralAnimation.LegsAnimator.{Start,OnEnable,Update,LateUpdate}`
  is empty (census misses the virtual FimpIK_Limb Update/Init/PreCalibrate; ported by hand).
- Horse path: 2 legs, StraightDown Linecast from hips height, Detach on miss, `UseGluing` off (Gluing_Update returns at
  its blend check), `DisableCustomModules` on (LAM_RotationStability never runs), Mecanim null, spine_3 hub `Detailed`.
- `TODO(exact)` (`grep -rn 'TODO(exact)' crates/rsf-vehicle/src/legs`): every `LegsEnv::u_*` Unity built-in, the
  root-space matrix (vanilla caches `worldToLocalMatrix`), lossy scale, `SetPositionAndRotation`, unreached gluing/module/
  non-horse raycast branches.
- `LegsEnv` (new): `delta_time`, `time`, `unscaled_time`, `linecast`, `sphere_cast`, `body_velocity`, `u_*` leaves.
- Exact pass: wire into the horse tick (RidableHorse toggles `.enabled`, sets `HipsHeightStepSpeed`), capture vectors.
- Vanilla `RidableHorse.Load` → `ApplyBreed` sets `health = MaxHealth()` when the saved breed differs from
  `currentBreedIndex` (-1 at spawn, RidableHorse.cs:73/807). Ours' `truth::horse::record_max_health` sets only the max
  (the snapshot load is a live server's state, not a vanilla Load): don't route it through `horse_parts::apply_breed`.
