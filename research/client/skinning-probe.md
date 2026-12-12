# Skinning/animation stage 0 probe (2026-11-21)

Stage 0 of `research/client/skinning-animation.md` §4. Client build 26140533, Unity 6000.3.15x1,
install `C:\Program Files (x86)\Steam\steamapps\common\Rust\Bundles` (`install::client_bundles`).
- Type trees: `target-state/release/rsf-assets-scan.exe --dump-trees 74,90,91,95,137,221`.
- Per-target and census numbers: throwaway `crates/rsf-assets/examples/anim_probe.rs` (uncommitted;
  `anim_probe <path substr>...` | `--census`), built in PowerShell with `CARGO_BUILD_RUSTC_WRAPPER=''`.

One tree hash per class in this build: 74 `0xdb66306e740d4302`, 90 `0xeb6b3d1f2df88b0c`,
91 `0xe5603bc425362af6`, 95 `0x5f2d0ac7ec6d4e22`, 137 `0x1ce077112055fa19`, 221 `0x4f7bb7c901c7ba41`.

## 1. Verdict per target

| Prefab | Animator on | Avatar | Rig | Controller | Layers | States | Blend trees (non-leaf) | Params |
|---|---|---|---|---|---|---|---|---|
| `rust.ai/agents/bear/bear.prefab` | `Skin` | `bearAvatar` (40 nodes, rootMotionBone=1) | **Generic** | `Bear.anim2` | 1 | 38 | 1x 1D | `walkSpeed`, `prowlWeight` (float) |
| `rust.ai/agents/wolf/wolf2.prefab` | `wolf` | `wolfAvatar` (43 nodes) | **Generic** | `Wolf.anim2` | 1 | 33 | 1x 1D | `walkSpeed`, `prowlWeight` |
| `prefabs/player/player_model.prefab` | root | `RustPlayerAvatar` (83 nodes; human skeleton 62; 22/25 human bones mapped; `m_Scale` 0.9766) | **Humanoid** | `PlayerAnimation` | 5 | 111 | 21x 1D, 2x 2D simple, 13x 2D freeform | 61 |
| `weapons/rock/rock.viewmodel.prefab` | `v_rock` + `CameraAnimation` | `v_rockAvatar` (65) / none | **Generic** | `rock.anim` / `rock.vmcamera` | 1 / 1 | 14 / 13 | none | 6 / 0 |
| `weapons/ak47u/ak47u.viewmodel.prefab` | `v_ak47u` + `CameraAnimation` | `v_ak47uAvatar` (76) / none | **Generic** | `ak47u.anim` / `ak47u.vmcamera` | 1 / 1 | 11 (2 AnyState) / 10 | 2x 1D | 8 / 0 |
| `weapons/hatchet/hatchet.viewmodel.prefab` (stone/concrete/diver/frontier same) | `v_hatchet` + `CameraAnimation` | `v_hatchetAvatar` (65) / none | **Generic** | `stonehatchet.anim` / `.vmcamera` | 1 (IK pass) / 1 | 10 / 9 | none | 9 / 0 |

- No target's Animator points at an AnimatorOverrideController. Class 221 (153 objects) is applied
  only at runtime (`HeldEntity.HoldAnimationOverride` on `PlayerAnimation`). No target has a legacy
  `Animation`.
- SMRs:
  - bear: 5 (`Bear_LOD0..3`, `BearFur_LOD0`), 32 bones each.
  - wolf2: 5, 37 bones each.
  - player_model: 0.
  - Viewmodels: 1-4 weapon SMRs (1-10 bones). The arms are added at runtime (`baseSkinPieces`).
- Each viewmodel has two Animators. One drives the weapon rig. The other, `CameraAnimation`, is a
  1-transform rig: its clips carry position (attr 1) plus Euler rotation (attr 4, customType 4) and
  `m_HasGenericRootTransform=1`.
- `Bear.anim2` reuses wolf state and clip names (`wolf_atk_1_rm_InPlace`, ...). Bindings are CRC32
  path hashes, so check in stage B that these clips hash to bear bone paths.
- PlayerAnimation layers (all blend mode 0 = override, default weight 0; the runtime sets weights):

  | Layer | Content | bodyMask (HumanPoseMask) |
  |---|---|---|
  | 0 | locomotion, 18 states | full |
  | 1 | upper-body actions, 36 states | `3ffc00,30ffffc0,7f806` + 83-entry SkeletonMask |
  | 2 | gesture start/loop/end | full |
  | 3 | gestures, 46 states | `3ffffe,f0ffffc0,7f807` |
  | 4 | dances/kick, 8 states | full |

- PlayerAnimation params (61, partial; types 1 float, 3 int, 4 bool, 9 trigger): forward, right,
  rotationYaw, turnAngle, aiming(f), speed, up, waterlevel, ducked, grounded, onLadder,
  onRopeLadder, deploy/reload/attack/attack_alt/throw (t), randomAttack(i), attack_damaging,
  posing, relaxGunPose, poseType, usePoseTransition, ladderType, left/rightFootIK, vehicleSteering,
  vehicleAimYaw(Speed), freefall, onPhone, crawling, isFishing, hasParachute, nonGroundedTime, ...
- Viewmodel params: `rock.anim` lastAttack(i), throw(t), aiming(b), ironsightsEnabled/strength(f),
  admire(t). `ak47u.anim` ironsights×2, reload, randomAttack(i), deploy, holster, dryfire, admire.
  `stonehatchet.anim` holster, attack, deploy, attack2, throw, aiming(b), ironsights×2, admire.
- Clip counts (`m_AnimationClips` refs/unique): PlayerAnimation 295/271, bear 45/39, wolf 38/37,
  rock 11/11, ak47u 12/12, hatchet 10/10, vmcamera 9-13/3-4. Every state has a BlendTreeConstant,
  but most are single-leaf wrappers. The blend-tree column counts only nodes with children.

## 2. Clip sample

- Every sampled clip has `m_Legacy=0` and `m_Compressed=0`.
- Every editor curve vector is empty (`m_Rotation/CompressedRotation/Euler/Position/Scale/Float/PPtrCurves`).
- Data is only in `m_MuscleClip.m_Clip.data`.

Bindings are `(typeID,customType):n`. Transform attrs: 1=T, 2=R, 3=S, 4=Euler.

| Clip (controller) | Rate | Len s | Streamed u32 / curves | Dense frames×curves | Const | Bindings |
|---|---|---|---|---|---|---|
| wolf_atk_1_rm_InPlace (wolf, bear) | 60 | 1.03 | 18,493 / 147 | 0 | 122 | (4,0):78 = T9 R35 S34 |
| Wolf_GrowlRunToWalkBack (wolf, bear) | 60 | 5.87 | 58,769 / 154 | 0 | 132 | (4,0):83 |
| player held-attack-hit | 24 | 0.05 | 510 / 25 | **3×48** | 57 | (95,8):130 |
| player 3p_climb_up | 30 | 1.27 | 19,561 / 178 | 0 | 26 | (95,8):130 + (4,0):20 |
| player 3p_sit_driving_snowmobile_lean_fwd_left | 30 | 2.0 | 7,019 / 154 | 0 | 80 | (95,8):130 + (4,0):30 |
| player idle_stand_heli_reardoor_weapon | 24 | 0.42 | 2 / 0 | 0 | 130 | (95,8):130, constant only |
| rock idle | 30 | 10.67 | 147,564 / 91 | 0 | 317 | (4,0):117 |
| ak47u idle | 30 | 2.0 | 743 / 27 | **62×3** | 405 | (4,0):125 |
| ak47u admire | 30 | 5.0 | 104,608 / 137 | 0 | 444 | (4,0):169 |
| hatchet idle | 24 | 12.0 | 115,132 / 79 | 0 | 392 | (4,0):136 |
| vmcamera_idle | 30 | 0.07 | 115 / 6 | 0 | 0 | (4,0):1 + (4,4):1 |

- Humanoid clips have 130 Animator-typed muscle bindings `(95,8)`: root T/Q + IK goals + muscles.
  Prop and extra bones still use Transform bindings `(4,0)` in the same clip.
- Generic clips use Transform bindings only.
- `m_DenseClip.m_FrameCount`/`m_SampleRate` are always filled. Only `m_CurveCount>0` means dense
  data.
- Curve index order: streamed, then dense, then constant. Bindings consume curves in order: T3, R4,
  S3, Euler3, other 1.
- Many clips carry `m_Events` (2-19).

## 3. Whole-install census (5,629 AnimationClips, 1,564 Avatars)

**Clips**

| Measure | Clips | Share |
|---|---|---|
| Humanoid (any Animator binding) | 2,451 | 43.5% |
| Generic only | 3,116 | 55.4% |
| Neither (material/blend-shape/script bindings only) | 62 | 1.1% |
| With streamed data | 5,596 | 99.4% |
| With constant data | 5,535 | 98.3% |
| With dense data | 691 | 12.3% |
| Constant-only | 33 | 0.6% |
| `m_Legacy` | 6 | |
| `m_Compressed` | 0 | |

- Sample rates: 30 Hz 4,639 · 24 Hz 606 · 60 Hz 367 · 25 Hz 12 · 100 Hz 5.
- Payload: 141.3 M floats/u32 (streamed + dense + constant), about **565 MB** if all were resident.
- Bindings by (typeID,customType): Transform (4,0) 407,440 · muscle (95,8) 283,901 · Euler (4,4)
  478 · SMR blend-shape/material (137,20-22) 261 · Animator float (95,0) 162 · (225,0) 63 ·
  Renderer (23) 49 · (224,28) 20 · MonoBehaviour (114) 15 · GameObject (1) 14 · Light (108) 8.

**Avatars**: 18 of 1,564 are humanoid, all in content.bundle `CAB-e2446ae3…`: the player family
(RustPlayer, RustPlayer_UpdatedV4, MocapRustPlayer, RustPlayerModelExport_Alex), cinematic and
scientist rigs (CinematicPlayer, DiverSuit_Cinematic, OutbreakScientist, scientist_deaths,
scientist_hit_reactions), FAnnequinV2, T-Pose, Xsens, RoadSignJacket, and mocap sources (bow_01,
dance_01, exclaim_01, Hip Hop Dancing, talk_onehand). The other 1,546 have an empty `m_Human`
skeleton and `m_HumanBoneIndex` all -1.

## 4. Type-tree layouts (6000.3.x)

Notation:
- `T` = 3×f32, `Q` = 4×f32, `xform` = {t T, q Q, s T} (40 B), `[x]` = i32 count + elements.
- `OffsetPtr` = a lone `data` child, no extra bytes.
- "align" = align4 after the preceding bool/byte run (tree flag 0x4000).

**AnimationClip (74)**
1. `m_Name`, then `m_Legacy`/`m_Compressed`/`m_UseHighQualityCurve` (align).
2. Editor curves, all empty in practice: `m_RotationCurves` (Keyframe 88 B),
   `m_CompressedRotationCurves` (PackedBitVectors), `m_Euler/Position/ScaleCurves` (68 B),
   `m_FloatCurves` (28 B + attribute/path str, classID, script PPtr, flags), `m_PPtrCurves`.
3. `m_SampleRate` f32, `m_WrapMode` i32, `m_Bounds` (T,T), `m_MuscleClipSize` u32.
4. `m_MuscleClip`:
   - `m_DeltaPose`: `m_RootX`, lookAt T/Q, `m_GoalArray` [xform, wT, wR, hint T, hintW] (64 B),
     L/R `HandPose` {xform, `m_DoFArray` [f32], 4 f32}, `m_DoFArray` [f32], `m_TDoFArray` [T].
   - `m_StartX`, `m_StopX`, `m_LeftFootStartX`, `m_RightFootStartX`, `m_AverageSpeed` T.
   - `m_Clip.data`:
     - `m_StreamedClip {data [u32], curveCount u16, discreteCurveCount u16}`
     - `m_DenseClip {m_FrameCount i32, m_CurveCount u32, m_SampleRate, m_BeginTime, m_SampleArray [f32]}`
     - `m_ConstantClip {data [f32]}`
   - `m_StartTime`, `m_StopTime`, `m_OrientationOffsetY`, `m_Level`, `m_CycleOffset`,
     `m_AverageAngularSpeed` (f32).
   - `m_IndexArray` [i32], `m_ValueArrayDelta` [{start,stop}], `m_ValueArrayReferencePose` [f32].
   - 11 bools (`m_Mirror`, `m_LoopTime`, `m_LoopBlend`*, `m_StartAtOrigin`, `m_KeepOriginal*`,
     `m_HeightFromFeet`) (align).
5. `m_ClipBindingConstant`:
   - `genericBindings` [path u32 CRC, attribute u32, script PPtr, typeID i32, customType u8,
     isPPtrCurve u8, isIntCurve u8, isSerializeReferenceCurve u8] (28 B, align)
   - `pptrCurveMapping` [PPtr]
6. `m_HasGenericRootTransform`, `m_HasMotionFloatCurves` (align).
7. `m_Events` [time, functionName str, data str, objectReferenceParameter PPtr, float, int,
   messageOptions].

Streamed words (AssetStudio layout, not yet verified here): a sequence of frames, each {time f32,
keyCount u32, keyCount × {curveIndex u32, coeff[4] f32}}. The coefficients are a cubic in
(t - key time).

**Avatar (90)**
1. `m_Name`, `m_AvatarSize`.
2. `m_Avatar`:
   - `m_AvatarSkeleton` Skeleton {`m_Node` [parentId i32, axesId i32], `m_ID` [u32 path CRC],
     `m_AxesArray` [Axes 76 B: preQ Q, postQ Q, sgn T, limit min T/max T, length, type u32]}
   - `m_AvatarSkeletonPose {m_X [xform]}`, `m_DefaultPose`, `m_SkeletonNameIDArray` [u32]
   - `m_Human` Human:
     - `m_RootX`, `m_Skeleton`, `m_SkeletonPose`, L/R `Hand {m_HandBoneIndex [i32]}`
     - `m_HumanBoneIndex` [i32;25], `m_HumanBoneMass` [f32]
     - `m_Scale`, 4 twist + 2 stretch floats, `m_FeetSpacing`
     - `m_HasLeftHand`/`m_HasRightHand`/`m_HasTDoF` (align)
   - `m_HumanSkeletonIndexArray` [i32], `m_HumanSkeletonReverseIndexArray` [i32]
   - `m_RootMotionBoneIndex` i32, `m_RootMotionBoneX`, `m_RootMotionSkeleton`,
     `m_RootMotionSkeletonPose`, `m_RootMotionSkeletonIndexArray`
3. `m_TOS` map<u32 CRC32, path str>.
4. `m_HumanDescription`:
   - `m_Human` [boneName, humanName, limit {min/max/value T, length, modified}]
   - `m_Skeleton` [name, parentName, pos T, rot Q, scale T]
   - twist/stretch floats, `m_GlobalScale`, `m_RootMotionBoneName`, 3 bools

Humanoid test: `m_Avatar.m_Human.data.m_Skeleton.data.m_Node` is non-empty.

**AnimatorController (91)**
1. `m_Name`, `m_ControllerSize`.
2. `m_Controller.m_LayerArray` [LayerConstant]: `m_StateMachineIndex`, `m_StateMachineSynchronizedLayerIndex`,
   `m_BodyMask` {word0..2}, `m_SkeletonMask {m_Data [pathHash u32, weight f32]}`, `m_Binding`,
   `(int&)m_LayerBlendingMode` i32, `m_DefaultWeight`, `m_IKPass`, `m_SyncedLayerAffectsTiming`.
3. `m_StateMachineArray` [StateMachineConstant]:
   - `m_StateConstantArray` [StateConstant]:
     - `m_TransitionConstantArray` [TransitionConstant]: `m_ConditionConstantArray` [mode u32,
       eventID u32, threshold f32, exitTime f32], `m_DestinationState`, `m_FullPathID`, `m_ID`,
       `m_UserID`, `m_TransitionDuration`, `m_TransitionOffset`, `m_ExitTime`, `m_HasExitTime`,
       `m_HasFixedDuration`, `m_InterruptionSource` i32, `m_OrderedInterruption`,
       `m_CanTransitionToSelf`
     - `m_BlendTreeConstantIndexArray` [i32]
     - `m_BlendTreeConstantArray` [{`m_NodeArray` [BlendTreeNodeConstant]}]. Each node:
       - `m_BlendType`, `m_BlendEventID`, `m_BlendEventYID`, `m_ChildIndices` [u32]
       - `m_Blend1dData {thresholds [f32]}`
       - `m_Blend2dData {positions [V2], magnitudes, pairVectors [V2], pairAvgMagInv, neighborList [[u32]]}`
       - `m_BlendDirectData {childBlendEventIDs [u32], normalized bool}`
       - `m_ClipID` u32 (index into `m_AnimationClips`), `m_Duration`, `m_CycleOffset`, `m_Mirror`
     - ids `m_NameID`, `m_PathID`, `m_FullPathID`, `m_TagID`, `m_SpeedParamID`,
       `m_MirrorParamID`, `m_CycleOffsetParamID`, `m_TimeParamID`
     - `m_Speed`, `m_CycleOffset`, `m_IKOnFeet`, `m_WriteDefaultValues`, `m_Loop`, `m_Mirror`
   - `m_AnyStateTransitionConstantArray` [TransitionConstant]
   - `m_SelectorStateConstantArray` [{transitions [destination, conditions], `m_FullPathID`, `m_IsEntry`}]
   - `m_DefaultState`, `m_SynchronizedLayerCount`
4. `m_Values {m_ValueArray [m_ID u32 = name CRC (see m_TOS), m_Type u32, m_Index u32]}`.
5. `m_DefaultValues`: position [T], quat [Q], scale [T], float, int, bool (align), `m_EntityIdValues` [4 B].
6. `m_TOS`, `m_AnimationClips` [PPtr].
7. `m_StateMachineBehaviourVectorDescription` {ranges map<{stateID, layer}, {start, count}>,
   indices [u32]}, `m_StateMachineBehaviours` [PPtr], `m_MultiThreadedStateMachine`.

Gotcha: the element node of `m_EntityIdValues` has an empty type name and byte_size 4. The
`object::Walker` reads it as an empty map (0 B), which desyncs the read if that vector is ever
non-empty. A typed reader must skip 4 B per element.

**Animator (95)**: `m_GameObject`, `m_Enabled` u8 (align), `m_Avatar` PPtr, `m_Controller`
PPtr<RuntimeAnimatorController> (class 91 or 221), `m_CullingMode` i32, `m_UpdateMode` i32, then 8
bools: applyRootMotion, linearVelocityBlending, stabilizeFeet, animatePhysics (align),
hasTransformHierarchy, allowConstantClipSamplingOptimization, keepAnimatorStateOnDisable,
writeDefaultValuesOnDisable (align). Culling mode: animals 1, player and viewmodels 0.

**AnimatorOverrideController (221)**: `m_Name`, `m_Controller` PPtr, `m_Clips` [original PPtr,
override PPtr].

**SkinnedMeshRenderer (137)**: the MeshRenderer Renderer prefix (`typed/scene.rs`) through
`m_MaskInteraction`, minus the additional/enlighten vertex streams; then `m_Quality` i32,
`m_UpdateWhenOffscreen`, `m_SkinnedMotionVectors` (align), `m_Mesh` PPtr, `m_Bones`
[PPtr<Transform>] (align), `m_BlendShapeWeights` [f32], `m_RootBone` PPtr, `m_AABB` (T, T),
`m_DirtyAABB` (align).

## 5. Implications

- **Stage C (animals) and stage E (viewmodels) are Generic only.** The sampler needs:
  - streamed Hermite, dense and constant decoders;
  - binding resolution: `path` CRC32 → `m_TOS` → Transform;
  - the T3/R4/S3/Euler3 curve layout;
  - Euler (4,4), for `CameraAnimation` only.

  No legacy or compressed-curve decoder is needed. The stage B estimate of 0.8-1.2k LOC stands.
- **Stage D (third-person players and scientists) needs Humanoid retargeting.** It covers all 2,451
  humanoid clips, on the RustPlayerAvatar family. The work:
  - muscles → bone rotations via `m_Human` Axes (preQ/postQ/sgn/limits);
  - the 25-bone HumanBone map;
  - twist distribution, root T/Q and IK goals.

  Keep the +~1k LOC retarget line. Mixed clips also carry Transform curves for prop bones, so the
  Generic sampler is reused inside them.
- **Controller runtime:** animals and viewmodels have 1 layer, 10-38 states, at most one 1D tree
  and ≤9 params. The player has 5 masked layers, 111 states, 1D + 2D simple + 2D freeform (gradient
  band) trees and 61 params. A ControllerConstant interpreter without 2D blending is enough for C/E. D adds the 2D trees and
  the layer masks.
- **Memory:** about 565 MB of curve data install-wide. Load clips lazily per controller. The
  largest single clips are around 600 KB (rock idle: 147 k words).
