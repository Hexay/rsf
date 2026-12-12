# Gen2 animal animation on the client (IL2CPP 26140533)

How vanilla's client drives Gen2 animals (`Rust.Ai.Gen2.BaseNPC2`: bear, wolf2, boar, stag, chicken),
read from `GameAssembly.dll` via `tools/il2cpp`. Paraphrased, no decompiled code. **V** = verified
in the decompile, **I** = inferred. VAs are 26140533. Method names are obfuscated, so this doc names them
by role plus their sha prefix.

## Components

- **`NPCAnimController`** (`Rust.Ai.Gen2`, an `EntityComponent<BaseEntity>`) does everything: it sets the
  params, handles the montage RPCs, does ground snap and slope conform, and drives FSpine/FLook. **V**
- **`RootMotionPlayer`** on the client has only a ctor and one serialized field, `rootBoneLocalZOffset`. It has
  no RPC handler, no `OnAnimatorMove` and no Update. **V** (methodDefinitions.tsv: one entry, 0x1811E9710)
- The montage RPCs that the server's `RootMotionPlayer` sends on the entity reach
  `NPCAnimController.OnRpcMessage` (vtable slot 28, the slot the EntityComponent base declares). **V**

### Serialized prefab fields (types header order, read them from the prefab MonoBehaviour)
`animationsPrefix` str, `animationBlacklist` str[], `animatorType` enum (0 default, 1 directional),
`animator`, `spineAnimator` (FSpineAnimator), `lookAnimator` (FLookAnimator), `tailAnimator` (TailAnimator2),
`maxPitchToConformToSlope` f, `onlyConformPitchToSlope` b, `posInterpSpeed` f, `rotInterpSpeed` f,
`snapVerticalOffset` f, `enableLookAtDuringLocomotion` b, `enableLookAtDuringProwl` b, `canSwim` b,
`forceDisableGroundSnap` b, `sleepingPoseState`/`restingPoseState`/`pregnantPoseState` str,
`animationsWithLookAt` clip[], `animationsWithSpineDeform` clip[], `walkSpeedMultiplier` f. **V**
Private state follows (obfuscated). Animator is at +0x40, the pending montage `Nullable<int>` at +0x128, the last
position `Nullable<Vector3>` at about +0x98, and the ground `RaycastHit` at +0xC0 with its hit bool at +0xBC. **V** (offsets are from raw accesses)

### Hashes (`NPCAnimController+%c319c5fc..` .cctor 0x186DCD430, `Animator.StringToHash` of decrypted literals) **V**
Locomotion, walkSpeed, forward, right, prowlWeight, swimWeight, grazing, pregnant, sleeping, resting,
frisky, interested, distanceToNavTarget, custom1, custom2. It also sets two static floats to 3.0: the FLook and
FSpine weight lerp rates.

## 1. Parameter driving: `NPCAnimController.Update` (0x186DC8100; MonoBehaviour Update, no LateUpdate)

Order on each run:
1. If the entity is null, return. Toggle `lookAnimator.enabled` (`%91c4dd47`, 0x186DBD1A0): it is on when the
   entity bool at +0x168 is set and `MainCamera.%d599c8b9(pos) <= 900`, a distance that may be squared.
   **V**/the meaning of the distance is **I**
2. If the entity bool at +0x169 is false, clear all cached state and return. **V** (+0x169 means "ready" or "active": **I**)
3. Throttle: when +0x168 is false (read as not visible, **I**), run only once `elapsed >= next`.
   `next = Random.Range(0, 0.1) + 0.2`. Each run stores `dt = elapsed` (a TimeSince since the last run) and resets
   the clock. A visible animal runs every frame. **V**
4. Read `pos = entity.transform.position`, which is the network-interpolated root. If there is no last position,
   store it and run the ground raycast. Otherwise `delta = pos - last` and `last = pos`.
   `speed = |delta| / dt`, or 0 when `dt <= 0`. This is the 3D magnitude, so it includes vertical motion. **V**
   If the entity has a parent, `delta` is converted to parent-local space, but `speed` is computed before that. **V**
5. **animatorType == 1** (directional): `v = model.InverseTransformVector(delta) / dt`. If v is finite, call
   `forward = v.z` and `right = v.x` through a damped setter (`%36003281..c36edac7`) with damp 0.3 and deltaTime
   `smoothDeltaTime * 10`. This path sets nothing else. **V**/the setter's identity is **I**
6. **Every other animatorType** (bear and wolf, which only have walkSpeed and prowlWeight):
   - `walkSpeed`: target `walkSpeedMultiplier * speed`, set with
     `Animator.SetFloat(id, target, dampTime 0.1, deltaTime = Time.smoothDeltaTime)` (SetFloatIDDamp). **V**
   - `prowlWeight`: target `1` if `BaseEntity.flags & 0x4000` (**Reserved6**), else 0. Same damp:
     0.1 with smoothDeltaTime. **V**
   - Zero-target rule for both: if the target is 0 and the current value is 0, do nothing. If the current value is
     positive, keep damping toward 0. If it is negative, set it to 0 directly. **V**
   - If the entity is a `LivestockAnimal` and its flags changed (cached flags, a `Nullable<Flags>`):
     `grazing` = flags bit 16 (Reserved8) or bit 22, `sleeping` = bit 19 (0x80000), `resting` = bit 26,
     `pregnant` = bit 29, `frisky` = bit 27 (all SetBool). Once only: `Animator.Play(hash, layer 0, t 0)` of
     `sleepingPoseState`, then resting, then pregnant, whichever flag (0x80000 / 0x4000000 / 0x20000000) is set
     first, if `HasState`. **V**
   - If the entity is a `CritterAnimal`: `interested` = flags bit 16 (Reserved8; that matches our critter.rs).
     For a `Frog`: `distanceToNavTarget` = distance(pos, frog field +0x314). **V**
   - If `canSwim`: `swimWeight` = a 0..1 remap of the water depth at `pos + forward * entity(+0x1A8)` over a range
     read from `%61fd37ed()+0x34` (SetFloat, no damp). **V** (call), **I** (exact remap and range)
7. Never set by the client: `Animator.speed`, `applyRootMotion`, layer weights during play, triggers. **V**
   (none of the 130 NPCAnimController methods call them, apart from the reset in §4)

The damping is Unity's `SetFloat(id, v, dampTime, dt)`, a critically-damped SmoothDamp on the parameter. Use
`smoothDeltaTime`, not `dt`, even when throttled. The per-species input is only `walkSpeedMultiplier`
(from the prefab). There is no speed clamp and no normalisation in code; the blend-tree thresholds do the rest. **V**
Server side: **Reserved6** is `FLAG_IS_ALERT`, set by `NPCNetworking.Tick` from `Senses.FindTarget`; ported in
rsf-server `animal/alert.rs` (docs/server/ANIMALS.md).

## 2. Rotation, turn, ground snap (same Update, on the model transform = this component's transform)

- There is no turn or yaw param. The entity root yaw comes from network interpolation. **V**
- The ground ray is `%2492afb0` (0x186DC6A60). It casts from `entity.pos + up*1.5` straight down, 3.5 m, mask
  0x59A12101, and keeps the hit and a bool. It runs from a batched work queue (`NPCAnimController+%b3b45ee7`
  `%8448054c`, which an OnEnable registration feeds) and on the first update. **V** (the queue's budget/rate was not traced)
- Snap is skipped when `forceDisableGroundSnap` is set, the entity check on +0x38 passes (**I**: parented or mounted),
  flags & 0x80 with `swimWeight > 0.01`, flags & 0x100, or there is no ground hit. When skipped: the model's
  `localRotation` slerps to identity and `localPosition` lerps to zero, with the same rates as below. **V**
- **Slope conform** (when `maxPitchToConformToSlope > 0`): `fwd = cross(hitNormal, -model.right)`, then
  `rot = inverse(parent.rotation) * LookRotation(fwd, hitNormal)`, then take euler. Pitch is wrapped to ±180 and
  clamped to ±max. Roll = euler.z (raw), or 0 if `onlyConformPitchToSlope`. Target is `Euler(pitch, 0, roll)`, and
  `localRotation = Slerp(localRotation, target, dt * rotInterpSpeed)`. **V** (the icall being Slerp is **I**)
- **Vertical snap**: `y = InverseTransformPoint(entity.transform, hit.point).y + snapVerticalOffset`.
  `localPosition.y` lerps toward y by `clamp01(dt * posInterpSpeed)`. x and z keep their current values. **V**
- FSpine `SpineAnimatorAmount` and an FLook weight each lerp toward 1/0 by `clamp01(dt * 3)`. The target is
  whether the current state is in `animationsWithSpineDeform` / look-at clips (or the locomotion/prowl look-at
  bools). FLook target = model pos + dir*100. TailAnimator2 is untouched here. **Deferred** (named only).

## 3. Montage RPCs: `NPCAnimController.OnRpcMessage` (`%f6fa0e5a`, 0x186DBF150) **V**

RPC ids are StringPool ids, the same in out/truth/26139947/stringpool.json. Payload = `msg.read.Int32()`.

| RPC (id) | payload | client action |
|---|---|---|
| `CL_PlayMontageDelayed` (0xDE0CBE68) | i32 state hash | `%c5276784` 0x186DC0780: `pending = hash`; `CancelInvoke(playPending)`; `Invoke(playPending, delay)` (repeat -1) |
| `CL_PlayAdditiveMontage` (0x156236E2) | i32 state hash | `CrossFadeInFixedTime(hash, 0.25 s, layer 1, offset 0, normT 0)` right away |
| `CL_StopMontage` (0x1F01A245) | none | `%ac5e17f0(0.25)` 0x186DBCC80: clear pending, cancel the invoke, `CrossFadeInFixedTime(hash("Locomotion"), 0.25, layer -1, 0, 0)` |

- `playPending` (`%4c85758a`, 0x186DC0F40): `CrossFadeInFixedTime(pending, 0.25 s, layer 0, offset 0, normT 0)`.
  The hash is a short state name (not a full path), and it does not clear `pending`. **V**
- **"Delayed"**: `delay = entity.virtual[slot 1001](1)`. That is `BaseEntity.%afcf9b46` (0x18387E130), which
  returns 0 if an entity bool at +0xB8 is set, else `max(0, %60af84ef.e2193f9d())`. That helper returns 0.1 s for
  normal players, or a static (convar) when the local player's flags 0x80 or 0x4 are set. So the clip starts one
  interpolation delay after the RPC arrives, in line with the interpolated position. **V** (body; slot 1001 is
  `GetInterpolationDelay`, see docs/archive/il2cpp/interpolation.md §2)
- **Additive on layer 1**: bear and wolf controllers have one layer, so Unity rejects the call (invalid layer) and it
  does nothing. Check whether the other species have a layer 1. **I**
- Return to locomotion after a montage ends is the controller's own transitions. Only Stop forces `Locomotion`. **I**
- **Root motion on the client**: nothing calls `applyRootMotion` or handles `OnAnimatorMove` (neither component has
  one), so it follows the prefab's `Animator.m_ApplyRootMotion`. The model's x and z offsets are never corrected
  (§2), so in-place playback is what vanilla shows. The server moves the entity, and root motion is server-side
  only. **V** (absence in NPCAnimController/RootMotionPlayer), **I** (the prefab flag value; read it, bear clips are `*_rm_InPlace`)
- Several look-alike methods (`%4a98194c`, `%a8773715`, `%8b982b1c`, `%112f7e46`, `%17466725`, `%30c057b9`) are
  obfuscator decoys. They compare ids that are not in the StringPool (e.g. 0x24C865F2, 0xCA537948) and are not
  in the OnRpcMessage slot. Ignore them, and the 0x128-reading CrossFade clones (`%c41dd311` etc.) too.

## 4. Other state switches

- Pose states for Livestock (sleep, rest, pregnant: `Animator.Play`) and the flag bools: see §1.6. **V**
- `%f70d8d8c` (0x186DBC310, a virtual that resets state, **I**: pool or reset): clears the FLook/FSpine weights
  and cached state, calls `Stop(0.001)` (snap back to Locomotion), sets `walkSpeed = 0`, sets
  `SetLayerWeight(static int, 0)` when animatorType==0 (the static is never written, so it is layer 0 and a no-op),
  and sets `swimWeight = 0` if swim was used. **V**
- Death, ragdoll and corpse switching is not traced (it happens outside NPCAnimController). **Open**

## Port checklist (rsf-game)
1. Each frame (or every 0.2–0.3 s off-screen): `speed = |Δroot| / dt`. Then `walkSpeed` damps toward
   `walkSpeedMultiplier * speed`, and `prowlWeight` damps toward `flags & 0x4000 ? 1 : 0`. Both use damp 0.1 and
   smoothDeltaTime with Unity's SetFloat damp.
2. `CL_PlayMontageDelayed`: schedule `CrossFadeInFixedTime(hash, 0.25, 0)` after the interpolation delay
   (0.1 s), replacing any pending one. `CL_StopMontage`: cancel it and crossfade to `Locomotion` over 0.25 s.
   `CL_PlayAdditiveMontage`: crossfade on layer 1 if it exists.
3. Model child: vertical ground snap and slope pitch/roll as in §2, from prefab `posInterpSpeed`,
   `rotInterpSpeed`, `snapVerticalOffset` and `maxPitchToConformToSlope`.
