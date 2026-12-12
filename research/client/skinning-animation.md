# Skinned meshes + animation for rsf-game: scope (2026-11-21)

Client build 26140533 (`appmanifest_252490.acf`, read by `rsf-assets/src/install.rs:59`), Unity
**6000.3.15x1-13** (UnityFS header of every bundle; `UnityPlayer.dll`). Server-side citations use the
26139947 managed DLLs decompiled per type with `ilspycmd -t`. `out/decomp/26139947` was absent this
session, and the il2cpp Ghidra project was locked by another session. Earlier audit, now partly
stale: `research/12-client-assets.md` §4 rows Mesh/SkinnedMeshRenderer/Avatar/AnimationClip and §6
items 9-12.

## 1. rsf-assets today

| Item | Status | Where |
|---|---|---|
| Mesh skin channels (Unity 6 has no `m_Skin`): ch12 BlendWeight, ch13 BlendIndices (u32x4) | decoded | `typed/vertex.rs:17-18,31-32,43-44`; test `typed/tests.rs:92-93` |
| `m_BindPose`, `m_BoneNameHashes`, `m_RootBoneNameHash`, `m_BonesAABB` | decoded | `typed/mesh.rs:36-40,116-121` |
| `m_Shapes` (blend shapes) | decoded (vertices/shapes/channels) | `typed/mesh.rs:34,116`; `typed/mesh_parts.rs:36-105` |
| `m_VariableBoneCountWeights` | raw `Vec<u32>`, not expanded | `typed/mesh.rs:41,123` |
| SkinnedMeshRenderer (137) | constant only, no reader | `serialized.rs:20` |
| Avatar 90, AnimatorController 91, Animator 95, Animation 111, AnimatorOverrideController 221, AnimationClip 74 | none (scanner display names only) | `bin/rsf-assets-scan/report.rs:29-39` |
| Clip curve formats (`m_StreamedClip`, `m_DenseClip`, `m_ConstantClip`, `m_ClipBindingConstant`, `GenericBinding`) | none | no crate hits |
| Generic typetree read (`object::read`/`read_pruned`, `Value`) | works for all of the above | `object/mod.rs:15-30`, `object/value.rs:5-87` |

- `12-client-assets.md:66` says skin channels are not extracted. That was true of the old `Value`
  `mesh.rs`; the typed decoder replaced it.
- Every bundle carries type trees, and each of the classes above has exactly one tree hash in this
  build. A typed fast-path (`typed/*` pattern: tree hash gate + cursor) is cheap per class.
- From the earlier audit (`12-client-assets.md:78`): every sampled clip is Mecanim (`m_Legacy=false`,
  `m_Compressed=false`). Data is in `m_MuscleClip.m_Clip.data`: streamed (Hermite keys) in 99%,
  dense in 13%, constant in 99%. Bindings resolve through `m_ClipBindingConstant` → CRC32 path hash →
  Avatar/Controller `m_TOS`.
- **Still unknown: are the player/animal rigs Generic or Humanoid?** Humanoid clips store muscle
  curves (Animator-typed bindings). Playing them needs the Avatar's human description
  (muscle→bone retarget), which is a large job of its own. Stage 0 settles this.

Census (prebuilt `target-state/release/rsf-assets-scan.exe`, all 23 bundles):

| Class | Objects | Files |
|---|---|---|
| SkinnedMeshRenderer | 12,234 | 40 |
| Animator | 3,875 | 42 |
| AnimationClip | 5,629 | 6 |
| Avatar | 1,564 | 1 (content.bundle) |
| AnimatorController | 599 | 16 |
| AnimatorOverrideController | 153 | 4 |
| Animation (legacy) | 201 | 9 |

Bundle split (`12-client-assets.md:25-31`): content.bundle holds most clips, Avatars and
controllers. `skinnables.preload.bundle` holds 609 SMR, 129 Animator and 118 controllers (skins).

Gotcha: `cargo run` of the scanner fails in Git Bash, because `.cargo/config.toml:3` wraps rustc
with `tools/rustc-wrap.sh` (os error 193). Use the built exe or a PowerShell shell.

Prefabs (all in scene `AssetScene-prefabs`, `Bundles/AssetSceneManifest.json:253`; roots in
`assetscenes.bundle`):

| Prefab | What it holds |
|---|---|
| `Assets/Prefabs/Player/player.prefab` | BasePlayer + `ViewModel` MonoBehaviour, **no renderer** |
| `player_model.prefab` | 1 Animator + `SkinnedMultiMesh`, `PlayerModel`, `PlayerAnimationEvents`, **no SMR**: the body is assembled at runtime from SkinSets + wearables (§3) |
| `Rust.Ai/Agents/{Bear,PolarBear,Boar,Chicken,Stag,Wolf2}.prefab` (manifest 9114-9275) | bear and wolf2 each hold 1 Animator + 5 SMR, self-contained, the easiest first target |
| 25 `ScientistNPC_*.prefab` (9193-9217) | no Animator/SMR; they use the player_model path like players |
| 218 `*.viewmodel.prefab` (e.g. `v_handcuffs.viewmodel.prefab`, manifest 7196) | one per held item |

## 2. rsf-game today

- **Bevy 0.20.0** (`crates/rsf-game/Cargo.toml:20-26`).
  - `bevy_pbr`/`bevy_mesh` are enabled.
  - `bevy_animation`, `bevy_gltf` and `bevy_scene` are **not**.
- **Mesh build:** `mesh.rs:14-23,89-112` builds position, normal, tangent, UV0-1, UV2/3 (custom,
  `material/vertex.rs:9-12`) and color. There is no `ATTRIBUTE_JOINT_INDEX`/`JOINT_WEIGHT`.
- **Prefab walk:** `prefab/walk.rs:166-171` keeps Transform, MeshFilter, MeshRenderer, MonoBehaviour
  and LODGroup. Class 137 falls into `_ => {}`, so **skinned parts are dropped silently**. A draw
  needs MeshFilter + MeshRenderer (`walk.rs:199`).
- **Spawn:** `Mesh3d` + `MeshMaterial3d` (`spawn.rs:206-215`).
- **Materials go through Bevy's mesh pipeline:**
  - `RustMaterial = ExtendedMaterial<StandardMaterial, RustSurface>` (`material/gpu.rs:24`, `app.rs:104`).
  - The RRP deferred path uses Bevy's `DeferredPrepass` (`rrp/mod.rs:113-121`) with our own
    vertex/fragment shaders (`gpu.rs:204-211`).
  - It has its own fullscreen lighting pass on `MeshPipeline`'s view layout (`rrp/lighting.rs:1-37`).
  - Shadows use Bevy's directional shadow pass with our caster shader (`gpu.rs:214-216`, `rrp/shadow.rs:1-3`).
  - `RustSurface::specialize` (`gpu.rs:218-226`) only extends the MeshPipeline descriptor
    (`vertex.rs:16-40`, `rrp/caster.rs:25-55`). So Bevy's `SkinnedMesh` joint buffer, skin bind
    group and `SKINNED` key should still be produced for a mesh with joint attributes.
- **What actually blocks skinning is the shaders.**
  - `assets/shaders/rust_surface_io.wesl:1-3` is "static meshes (no skinning or morph targets)" and
    always uses `get_world_from_local(instance_index)` (:50-53).
  - `rrp_caster.wesl:1-2,37-38` is the same.
  - Fix: an `@if(SKINNED)` branch calling `bevy_pbr::skinning::skin_model(joint_indices,
    joint_weights, …)` in both, as Bevy's `mesh.wgsl` does. The 0.20 symbol names are unverified.
  - Lighting reads only the G-buffer, so skinned draws are lit for free.
- **Grass** is the only custom `SpecializedMeshPipeline` (`grass/render/pipeline.rs:104-112`) and is irrelevant here.
- **Other players:** blue capsules (`net/entities.rs:248-262`, `net/markers.rs:1,6-9,42-44`). The own
  player is hidden (:259-261). Movement is interpolated via `NetTarget`.
- **Animals/NPCs:** go through `PendingPrefab` (`entities.rs:263-269`). Their SMR bodies are dropped,
  so little or nothing draws. Unresolved prefabs get magenta cubes (:270-275).
- **Held items/viewmodels:** none. `play/` has belt UI and swing logic only (`play/act.rs:99`, `play/slot.rs:61`).

## 3. Vanilla side

Client logic is IL2CPP. In the server build, everything below except data fields is stripped. Route
for each client-only formula: `task il2cpp -- decomp <Type.Method>` on 26140533.

**Player model assembly**
- `PlayerModel` keeps fields and statics only.
  - Skins: `MaleSkin`/`FemaleSkin`/`MannequinSkin` (SkinSetCollection), `skinType` (1 = female, `PlayerModel.IsFemale`).
  - Appearance numbers: skin/mesh/meshSub/hair/dye in [0,1].
  - Animator setup: `DefaultHoldType`, `legsAnimator` (FIMSpace LegsAnimator IK), `upperBodyMask`/`fullMask`.
  - Bones and IK: `SpineBones`, prop bones, IK targets, `MountPoses` (0..38, Standing = 128).
- **Animator parameter hashes** (`PlayerModel` statics):
  - Locomotion: speed, acceleration, rotationYaw, turnAngle, turning, forward, right, up, ducked,
    grounded, crawling, waterlevel, nonGroundedTime.
  - Actions: attack, attack_alt, deploy, reload, throw, holster, aiming.
  - Poses and mounts: relaxFloat, onLadder, ladderType, posing, poseType, relaxGunPose, sitting,
    vehicleAimYaw(Speed), vehicleSteering, playerBoatSteering, usePoseTransition.
  - IK and other states: left/rightFootIK, hasParachute, deployParachute, waitingToCatch.
- **Appearance selection:**
  - `SkinSetCollection.Get(meshNumber, sub)` = `Skins[floor(meshNumber·len)].GetSkinSet(sub)`.
  - `SkinSet` = Head/Torso/Legs/Feet/Hands GameObjectRefs, `SkeletonRoot`, `SkinColour` gradient
    (`GetSkinColor`), `HairCollection`, materials.
  - How the per-userid numbers are seeded is **client-only**.
  - The server sends only `basePlayer.skinCol/skinTex/skinMesh` (-1 unless admin/dev) and `underwear`
    (`BasePlayer.Save`).
- **Clothing:**
  - `ItemModWearable.entityPrefab(Female)` → `Wearable`: `removeSkin`/`removeHair`, occupation
    masks, `followBone`, `PreserveBones`, cached `skinnedRenderers`/`boneRetargets`/`skeletonSkins`,
    `RenderersLod0..4` (`Wearable.CacheComponents`).
  - `Wearable.StripRig` deletes the wearable's own rig, so its SMR bones are re-bound to the player
    skeleton by bone name.
  - The assembler is `SkinnedMultiMesh` (`Part{wearable, item}`, `skeleton`, `SkeletonSkinLod`).
    `BoneRetarget`/`SkeletonSkin` are stubs server-side and their logic is client-only.

**What drives animation over the network**
- **`ModelState`** (`crates/rsf-proto/src/generated/global/model_state.rs:5-20`): water_level,
  look_dir, flags, pose_type, inherited_velocity, ladder_type, guide_*, ducking, local shield
  pos/rot.
- **`ModelState.Flag`:** Ducked 1, Jumped 2, OnGround 4, Sleeping 8, Sprinting 0x10, OnLadder 0x20,
  Flying 0x40, Aiming 0x80, Prone 0x100, Mounted 0x200, Relaxed 0x400, Crawling 0x1000, Loading
  0x2000, HeadLook 0x4000, HasParachute 0x8000, Blocking 0x10000, Ragdolling 0x20000, Catching 0x40000.
- **Server flow:**
  - `BasePlayer.UpdateModelStateFromTick` → FinalizeTick → `BasePlayer.UpdateModelState`
    (server overrides) → `BasePlayer.SendModelState` = `ClientRPC "OnModelState"` on change.
  - Snapshot copy: `BasePlayer.Save` → `basePlayer.modelState`.
- **Aim:** `BasePlayer.GetNetworkRotation` = `Euler(viewAngles)` in EntityPosition. Speed and
  acceleration params are therefore derived client-side from interpolated position plus
  `inherited_velocity` (to confirm in il2cpp `PlayerModel` update).
- **One-shots:**
  - `BaseEntity.SignalBroadcast` → `SignalFromServer(Ex)`: Attack, Alt_Attack, DryFire, Reload,
    Deploy, Flinch_*, Throw, Relax, Gesture, Eat, Startled, Admire.
  - `BaseProjectile`/`BaseMelee` broadcast Attack/Reload/DryFire.
  - Gestures: `BasePlayer.Server_StartGesture` → `Client_StartGesture`, plus `basePlayer.loopingGesture`
    and `GestureConfig` (FullBody/UpperBody layer).
- **Held third-person:** `HeldEntity.HoldAnimationOverride` (AnimatorOverrideController on the player
  controller), `handBone = "r_prop"`, `worldModelAnimator` ("deploy").

**Viewmodel**
- `ViewModel` (on the held prefab) → `viewModelPrefab` → `BaseViewModel` (fields: `ViewmodelType`,
  lazyaim, pivot, `MuzzlePoint`, `useViewModelCamera`, `baseSkinPieces` = arm SMRs).
- Clothed arms: `ItemModWearable.viewmodelAddition`, `ViewmodelClothingRandomiser`.
- Procedural motion: `ViewmodelBob` (walk 9 Hz/0.005, run 13/0.02), `ViewmodelLower`, `ViewmodelSway`,
  `ViewmodelPunch`. Server-side these are values only; their logic is client-only.

**Animals and NPCs**
- **Gen2 animals** (`Rust.Ai.Gen2.BaseNPC2`) send no ModelState. They animate from:
  - interpolated EntityPosition plus `NPCAnimController` (posInterp, slope conform, FSpine/FLook/Tail);
  - `RootMotionPlayer` RPCs `CL_PlayMontageDelayed(animHash)`, `CL_PlayAdditiveMontage`, `CL_StopMontage`
    (sent by `State_AnimalMontage.PlayMontage`);
  - flags.
  - Ours sends the same RPCs (`crates/rsf-server/src/animal/brain/env.rs:48,169`; pins in
    `animal/pins.rs:23`).
- **NPCPlayer/ScientistNPC** are BasePlayer-derived: modelState + held entity + signals, the same as
  players (`docs/server/NPCS.md` § Pins).

**Gaps in our stack**
- **rsf-server never sends `OnModelState`.** There are no hits in `crates/` and it is listed as not
  sent at `docs/server/REAL-CLIENT-JOIN.md:85`. Remote players' ModelState changes only on a fresh
  snapshot.
- rsf-client parses Entities/EntityPosition (`crates/rsf-client/src/world.rs:69-70`). Proto paths:
  `BasePlayer.model_state`/`held_entity`/`skin_*`, `Entity.base_player`/`held_entity`/`base_npc`.

## 4. Staged plan

LOC is rough new Rust; sizes assume the generic `Value` read first, typed fast-paths later.

| Stage | Work | Size | Depends on |
|---|---|---|---|
| **0 probe** (1 day) | Dump Avatar `m_TOS`, bear and player_model Animator → controller, 3 clips' `m_ClipBindingConstant`. Decide Generic vs Humanoid; count streamed/dense/constant per clip | scanner flag, ~150 | — |
| **A bind pose** | SMR reader (`m_Mesh`, `m_Bones` → Transform PPtrs, `m_RootBone`, materials, `m_AABB`); expand variable-count weights to top-4; joint attrs in `mesh.rs`; walk.rs 137 arm spawns bone entities (they're the existing Transform tree) + `SkinnedMesh`/inverse bindposes (Unity→Bevy flip conjugated: `S·B·S`); `@if(SKINNED)` in `rust_surface_io.wesl` + `rrp_caster.wesl`; Bevy 256-joint cap check | 0.5k + ~40 WESL | — |
| **B clip sampling** | Streamed (Hermite, per-frame key blocks), dense, constant decoders; binding → bone via CRC32 path; sampler writes bone local TRS (translate/rotate/scale; float curves ignored); loop one idle on the bear | 0.8-1.2k (+ muscle retarget ~1k if Humanoid) | A, 0 |
| **C animals** | `NPCAnimController` (locomotion blend from interpolated speed/turn, slope conform) + `CL_PlayMontage*` → clip by hash; needs the bear's controller states → clip names | 0.6k | B; il2cpp `NPCAnimController.*` |
| **D players (3rd person)** | `SkinnedMultiMesh` assembly: SkinSet parts on the player_model skeleton, skin colour/material; ModelState + velocity → Animator params; controller state machine (layers, transitions, 1D/2D blend trees, upper-body mask); HoldAnimationOverride per held item; signals → triggers | 1.5-2.5k | B; il2cpp `PlayerModel.*`, `SkinnedMultiMesh.*`; server `OnModelState` for live parity |
| **E viewmodel** | Spawn `viewModelPrefab` on the camera with its own Animator; deploy/attack/reload triggers from local input and signals; `ViewmodelBob/Lower/Sway/Punch`; viewmodel FOV camera | 0.8k | B (+ C/D's controller runtime) |
| **F clothing** | Wearable prefab SMRs rebound by bone name to the player rig; occupation masks hide body parts (`removeSkin`); `viewmodelAddition` arms; LOD by `RenderersLod*` | 0.6k | D (E for arms) |
| G blend shapes | Morph targets (rare: 3 meshes in a 1/10 sample) | 0.2k | A |

Verification per stage (`docs/client/FIDELITY.md`, `docs/client/STATE-DUMP.md`):

| Stage | How to verify |
|---|---|
| A | Vanilla is captured with `-disable-gpu-skinning` (FIDELITY.md:268), so Unity CPU-skins and captured vertex buffers are posed. A rest-pose/bind-pose offline test compares an SMR's bind-pose geometry vs ours. `drawmatch` (FIDELITY.md:913-943) shows today's skinned draws as vanilla-only MISSING; stage A should turn those into matched draws. Unit test: CPU-skin with identity bones = mesh positions. |
| B | Pin vanilla's animation clock (`pin_animation_clock`, FIDELITY.md:214,853). CPU-skin our sampled pose at time t and diff against vanilla's posed vertex buffer for the same draw (tolerance mm). Bone TRS has no dump today: add a Transform-subtree dump to the tracer `objects` (STATE-DUMP.md § objects) for bone-level diffs. |
| C/D | Director scene with a puppeted bear/NPC (server pins) or a second player in a fixed ModelState. Compare screenshot SSIM, plus a dump of vanilla Animator state (current state hash, normalized time, params) via the tracer vs ours. Needs `OnModelState` sent by rsf-server (or vanilla server) for live parity. |
| E | First-person fidelity shot with an item held at pinned time. drawmatch on the viewmodel camera draws. |
| F | Shots of a dressed player, with draw counts and materials per wearable from the state dump. |

Order recommendation: **0 → A → B on an animal (bear/wolf2: self-contained Animator + 5 SMR, no
runtime assembly) → C → D → E → F.** Animals exercise the whole pipeline with no SkinnedMultiMesh
or clothing dependency. The viewmodel is the most visible to the player, but it needs the Animator
runtime from C/D anyway.

## 5. Open decisions (human)

1. **Animator runtime:**
   - Port Unity's compiled AnimatorController (`m_StateMachineArray`, transitions, blend trees,
     layers/masks, override controllers): generic, so it covers all 599 controllers.
   - Hand-write a per-target animgraph (`12-client-assets.md:146` leaned this way).
   - Bevy `AnimationGraph` (needs the `bevy_animation` feature and conversion of Unity clips to
     Bevy curves; Bevy has no Mecanim-style transitions or override controllers).
   - Recommendation: our own sampler + a controller interpreter. Bevy for skinning only.
2. **First target:**
   - Animals (cheapest end-to-end).
   - Viewmodel (most visible).
   - Other players (most network-relevant, biggest job).
3. **Humanoid retargeting** if stage 0 finds muscle curves: implement Unity's muscle space, or bake
   bake per-avatar bone curves at load time. Runtime only: CLIENT.md forbids caching derived assets.
4. **Server work coupling:** add `OnModelState` broadcast to rsf-server now (small, server-side)
   so stage D can be checked against ours, or verify D only against vanilla servers first.
5. **Appearance seeding:** trace the client's userid → skin/mesh/hair numbers in il2cpp for exact
   faces, or accept random appearance initially.
6. **IK and procedural layers** (FIMSpace LegsAnimator foot IK, head/spine look via `TurnHead/Chest`,
   `NPCAnimController` FSpine/Tail): in scope for parity, or deferred.
7. **Skinning path:** Bevy GPU skinning (joint entities per bone, ~100+ entities per player × N) vs
   our own compute skinning pass, chosen if crowds (many players) become a frame-time problem.
