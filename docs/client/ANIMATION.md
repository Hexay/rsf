# Skinning and animation (rsf-game)

Stages A (bind-pose skinned render), B (generic clip sampling) and C (animals: controller
interpreter + drivers) of `research/client/skinning-animation.md` §4. Layouts and the stage 0
census: `research/client/skinning-probe.md`. Vanilla's animal driving, traced in IL2CPP:
`docs/archive/il2cpp/animal-animation.md`. Client build 26140533, Unity 6000.3.

Decisions (user): port Unity's Animator semantics ourselves (own clip sampler + controller
interpreter, not Bevy `AnimationGraph`); Bevy GPU skinning; animals (bear, wolf2) first; clips load
lazily per controller (when its prefab is walked), never cached to disk; foot IK / procedural
layers deferred.

## Architecture

| Layer | Where | What |
|---|---|---|
| Typed readers | `rsf-assets/src/typed/{skinned,clip,avatar,controller,controller_states}.rs` | SkinnedMeshRenderer (137), Animator (95), AnimationClip (74, Mecanim only), Avatar (90), AnimatorController (91). Tree-hash gated |
| Sampler | `rsf-assets/src/anim/{curves,clip,paths}.rs` | Bevy-free, Unity space. Streamed cubic keys, dense frames, constants; bindings → transform `Channel`s; `PathIndex` |
| Interpreter | `rsf-assets/src/anim/{graph,params,blend,machine,animator}.rs` | `Graph` (owned compiled controller + clip lengths), `Params`, blend-tree leaves, per-layer `LayerRun`, `Animator::step(dt)` / `play` / `cross_fade` / `samples` |
| Mixer | `rsf-assets/src/anim/mix.rs` | Σ w·value per (target, property); quaternion sign alignment; normalized read |
| Prefab walk | `rsf-game/src/prefab/{draws,skin,animator,components}.rs` | SMR draws with joints; Animator → `AnimatorDef` (graph, every clip bound to nodes, driven (node, property) set); `NPCAnimController` → `NpcAnim` (`animatorType`, `walkSpeedMultiplier`) |
| Runtime | `rsf-game/src/anim/` | `spawn`: `SkinnedMesh` + `AnimatorPlayer` (+ `Locomotion`); `AnimSet::Drive` (`locomotion`, `montage`), then `AnimSet::Pose` (`pose`: step, mix, write bone `Transform`s) |
| Net | `rsf-game/src/net/{entities,lerp/}`, `rsf-client/src/rpc.rs` | vanilla's lerp set and `PositionLerp` (prefab `syncPosition` + no bone parent, class overrides, BasePlayer rule; delay 0.1, smoothing 0.1, extrapolation per class: `docs/archive/il2cpp/interpolation.md`); prefab entities carry `NetFlags`; `ServerRpc::PlayMontage`/`StopMontage` → `PendingMontages` |
| Shaders | `assets/shaders/rust_surface_io.wesl`, `rrp_caster.wesl` | `@if(SKINNED)` → Bevy `skin_model` / `skin_normals` |

## Interpreter

Unity semantics as documented (Unity's native Animator is not decompiled), deterministic for
equal `dt` sequences (`tests_machine::deterministic_for_equal_steps`):
- State time is normalized and unwrapped; it advances by `speed × speedParam × Animator.speed /
  cycle`, cycle = Σ leaf weight × clip length × leaf `m_Duration`. Leaves share the normalized
  time; a leaf samples clip time `normalized × clip length` (`Clip::time_at` wraps or holds).
- `m_Duration` is a per-leaf cycle multiplier (1 / child time scale): bear walk leaves at
  thresholds 0.533/0.791/2.178 have 2.679/1.806/0.656, all = 1.428 / threshold. Inferred.
- 1D trees: the two thresholds around the parameter, linear, clamped. Direct trees: weights =
  parameters (normalized if flagged). 2D trees: first child only (TODO, no animal uses them).
- Transitions: any-state first (skipping self unless `canTransitionToSelf`), then the current
  state's. Exit time: crossed during (before, after] of this step, recurring each cycle below 1.
  Conditions If/IfNot/Greater/Less/Equals/NotEqual; triggers are consumed on firing.
- Fixed durations are seconds; normalized ones × the source state's cycle. Offset = destination
  start time. Weight = elapsed / duration, linear.
- Mid-fade: interruption source 0-4 picks the lists (ordered = only higher-priority source
  transitions). An interrupted fade (or a script `cross_fade` during one) freezes its blend as the
  source.
- Layers above 0 override by default weight; no masks or additive (animals have one layer).
  Selector (sub-machine) destinations are ignored (TODO, none in animals).
- Pose write: every (node, property) any controller clip drives is written each frame,
  `weight` of the way from the prefab's rest pose (Unity write-defaults; WD-off states are treated
  the same).

## Drivers (`NPCAnimController`, animatorType 0)

Evidence and VAs: `docs/archive/il2cpp/animal-animation.md`.
- The prefab MonoBehaviour is `Rust.Ai.Gen2.NPCAnimController` (namespaced script name);
  `walkSpeedMultiplier` is 1.0 on bear, wolf2, boar, stag and chicken.
- `walkSpeed` damps (0.1 s) toward `walkSpeedMultiplier × |Δ root position| / dt` (3D).
  `prowlWeight` damps toward `flags & 0x4000` (Reserved6). A zero target leaves 0 alone and snaps
  a negative value to 0. Damping = critically damped spring (`anim::smooth_damp`, GPG4 1.10);
  that Unity's damped `SetFloat` uses exactly this is assumed.
- `CL_PlayMontageDelayed(hash)`: after 0.1 s (vanilla's interpolation delay), cross-fade layer 0
  to the state in 0.25 s fixed; a newer one replaces a pending one. `CL_PlayAdditiveMontage`:
  layer 1 at once (absent on bear/wolf: no-op, as in vanilla). `CL_StopMontage`: cancel, fade to
  `Locomotion` in 0.25 s. Montage states return to Locomotion through their own exit-time
  transitions (all: exit 0.9, 0.25 s).

## Controllers (install, `anim::tests_controller::dump_animal_controllers`)

Bear, polar bear, wolf2, boar, stag, chicken: one layer, `Locomotion` (default) = one 1D tree on
`walkSpeed`; 32-43 montage states, each with one no-condition transition back. No any-state
transitions, no conditions, interruption source 0. `prowlWeight` is a parameter no tree reads.
Bear.anim2 reuses wolf states (`wolf_*`); about 15 of their 83 channels exist on the bear.

## Verification

- `cargo test -p rsf-assets --lib anim:: -- --include-ignored` (install tests return early
  without an install):
  - `tests_machine`: 1D weights, synced leaves + cycle scaling, exit-time fade, recurring exit
    times, trigger consumption, any-state self rule, frozen interruption, determinism, damping,
    mixer.
  - `animal_controllers_run`: six animal controllers; every walkSpeed blend sums to 1; every
    state cross-faded into returns to Locomotion (longest 14.67 s, boar/stag).
  - `bear_and_wolf_rigs_from_install`, `every_animation_object_decodes`, `binding_rule_census`:
    stages A/B (skins, default clips, curve continuity, binding rule; see "Binding rule").
- Offline demo: `rsf-game --prefab <animal> --anim-script "<t> speed <m/s>; <t> play <state>;
  <t> shot <name>; <t> quit" --shot-dir out/skin/<run> --zoom 2.5` (`anim/demo.rs`; the root
  walks a 1.5 m radius circle, so the locomotion driver sees real motion; `play` goes through the
  montage queue; each shot logs state and `walkSpeed`). `out/skin/wolf2-demo/` (idle, walk at
  1.2 m/s → walkSpeed 1.20, run at 5 → 4.99, `wolf_howl`, back in Locomotion) and
  `out/skin/bear-demo/` (`attack-1`).
- Replay: `rsf-game --map out/m2-26139947/proceduralmap.1000.12345.289.map --replay
  out/tap/26139947/tap.jsonl` with `RUST_LOG=rsf_game::anim=debug` applies vanilla's own montage
  RPCs (131 in the capture; 41 in a 30 s run on bear, boar, rabbit, squirrel, all naming a state
  of the instance's controller). Entity spawns are logged with positions at debug level.

## Needs a vanilla comparison

- Animator state dump (current state hash, normalized time, `walkSpeed`) on a puppeted animal vs
  ours, via the tracer (`docs/client/STATE-DUMP.md`): checks `m_Duration`, damping and exit-time
  crossing.
- Bone TRS dump (Transform subtree) at a pinned animation clock vs our pose; write-defaults for
  channels the current state lacks (bear on `wolf_*` states).
- Unity's damped `SetFloat` formula and `smoothDeltaTime` (we use the frame `dt`).

## Gaps

- Not ported: ground snap + slope conform of the model child, FSpine/FLook/tail, off-screen
  update throttling, animatorType 1 (`forward`/`right`), livestock/critter/swim parameters, death
  and ragdoll switches, root motion (`*_rm_InPlace` clips play in place; vanilla never applies it
  either), Animator culling modes, humanoid muscle clips (stage D), blend shapes,
  `DynamicSkinnedMeshBounds` (draws cull by bind-pose AABBs).
- Prowl = Reserved6 (`FLAG_IS_ALERT`); rsf-server sets it in its `NPCNetworking.Tick` port
  (`rsf-server/src/npc/networking.rs`, `rsf_ai::networking`).
- Montage hashes naming no state on the instance's controller are ignored (debug log).
- No live run against rsf-server: the corpus sessions with animals are gone from `out/`; the
  vanilla tap replay above covers the RPC path. Framing a replayed animal for screenshots
  (`--eye/--look`) did not work in replay mode.
- Fur shells (`BearFur_LOD0`, `WolfFur_LOD0`) draw through vanilla's translated Core/Fur pass;
  the body mesh under them translates too (MATERIALS-XLATE.md § Skinned); neither is compared
  with a vanilla frame of an animal.

## Binding rule

Clip bindings and the Avatar's `m_AvatarSkeleton` ids are CRC32s of paths relative to the
**avatar root**, not necessarily the Animator. `PathIndex` (`rsf-assets/src/anim/paths.rs`):
- Avatar root = the transform in the Animator's subtree under which the most skeleton ids
  resolve. Ties go to the shallowest. With no avatar or no hits, it is the Animator itself.
- Bindings resolve by exact path relative to that root. There is no suffix matching.

Evidence (build 26140533 data):
- bear, polarbear, stag and crocodile have their Animator on a `Skin` wrapper; relative to it 0
  clip channels bind (bear 0/3337), yet they animate in vanilla. Their skeletons resolve relative
  to `Skin/bear`, `Skin/stag`, `Skin/Main Pivot Offset-Spine Animator-Skin`. wolf2, boar,
  chicken, tiger, panther, rock.viewmodel resolve 100% at the Animator.
- The avatar does not name its root (`m_SkeletonNameIDArray[0]` = 0, Generic avatars ship
  `m_HumanDescription.m_Skeleton` empty); UnityPlayer.dll registers
  `Animator::get_avatarRoot_Injected`.
- Census `anim::tests_census::binding_rule_census`: 738 Animators, 278 avatars, 22 re-rooted;
  the rule agrees with exact-then-suffix matching on every re-rooted binding and drops 29 suffix
  false positives. Unverified: Unity's tie order.
