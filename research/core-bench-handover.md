# Core bench gaps, round 7 (fix-core-bench2)

Worktree /srv/agents/work/rf-core-bench2, branch fix-core-bench2 from origin/master ab91d4f21.
Master at start (`porttags progress --systems --rev origin/master`): (none) 5947 called, 4177 covered,
1073 verified, 1770 unported; all systems verified 1882.

## Method

- Candidates: every `out/core-vec/vec-core-*/*.jsonl` whose name is in no `data/vectors/server` dir
  (43 tags). Exploration runs copy them into an untracked `data/vectors/server/zz-cand`; proof runs move
  it out (`out/core-bench2/zz-cand`). Never commit zz-cand.
- Bench: `RSF_VECTORS_ALL=1 RBUILD_PREFER=remote tools/locked.sh build nice -n 10 cargo test --profile sim
  -p rsf-server --test vectors -j 4 -- --nocapture`, logs `out/core-bench2/bench*.log`;
  control (master code) `out/core-bench2/bench-master-control.log`.
- Per-vector moves: scratchpad `core-bench2/outdiff.py <a.log> <b.log> [cand.txt]` (MOVE lines = data
  vectors changing category; CAND = candidate counts).
- Claim rule: every vector of the tag passes, 0 skip, no known line, body without TODO(exact).

## Pushes

1. 624db5f59 (slice 1 = 5418a33ea + origin/master b7182d78e + retag revert): `hold_active_item`
   bench shim, claims GetModifiersMovementMultiplier, IsRelaxed, get_displayName. The property
   retags (get_IsAdmin & co.) were reverted: porttags lint counts a renamed tag as a new port fn
   needing vectors or a Vector-Skip, and none of the 7 is claimable yet. Retag each one together with
   its claim.
2. 868581def (SleepingBag.Load, behaviour) + ba77f7878 (get_favourite/get_showOnCompass claimed).
3. 9c38d7cc3 (BuildingBlock customColour on `Block`, behaviour). Not claimed: its vectors fail on the
   neighbour-less capture (model 2 vs 0).
4. 5f5eead7a: BaseCombatEntity.Heal claimed (OnHealthChanged on a change; `network::send_network_update`
   reads GetSubscribers). Its message's "vectors only" is wrong: Heal is hit in 21 entries (coverage
   `hits` is a name list; grep `"BaseCombatEntity.Heal"`, not `":count`). A/B master a3f7cdd44 vs it
   on the 14 + 8 Heal entries: state equal, coverage +GetSubscribers only.
5. 5433fcdbb: held_port LightsOn/IsDeployed read `Held.flags` (latent: no live caller read the wrong
   store); ShouldLightsBeOn calls them. A/B parent vs it on 22 entries: coverage +LightsOn/+IsDeployed
   only. SetLightsOn not claimed (player-less weapon capture).

Per-item proof is from the commit (detached worktree), never a dirty tree; A/B against the parent.

Proof: `tools/ab-bytes.sh` master b7182d78e vs each push point on 14 entries (combat-kill-s3
combat5-rad-s9 building-demolish-s1 build2-portal decay-foundation-s24 world-paint loot-countdown
clocks3-loot-s30 ai5-roam antihack3-utf8tp-s8 bagpose-savedlaunch-s6 metab-respawn-s30
deaths3-prevlives-s3 social2-poi-s38): only coverage.json differs, by the 4 renamed tags; control
master vs master identical. Logs out/core-bench2/ab2-*.log. Bench master 1765/202/494/0 → head
1779/202/494/0, only the 14 claimed vectors new.

What the A/B did not exercise:
- Bags: 19 entries' window.sav hold a bag (`out/core-bench2/entry-bags.txt`; most may be camper-van
  module bags); only social2-poi-s38 (38400) has a deployed player bag among the three checked; its
  end saves agree A vs B, so it was saved with default fields or died. No entry loads a bag with a
  deployer, favourite or compass set: the vectors are the only proof (round 8: a capture loading one).
- Colours: ours' save starts from `Restored` (entity/save.rs), so a loaded colour was already
  networked and saved; the push changes ours' state only (`get_customColour`). No byte change is
  possible on load; the vectors are blocked by the capture gap below.

## Rule: rename a property tag in the commit that claims it

Lint counts a renamed tag as a new port fn (vectors or Vector-Skip). These 7 keep master's bare name
until claimed; their vectors key on the accessor, so they read "not ported" meanwhile:

| tag (vector name) | blocker |
|---|---|
| BasePlayer.get_InGesture | TODO(exact) body (no gestures); pre `gestureFinishedTime` unsettable |
| BasePlayer.get_IsBeingSpectated | TODO(exact) body (SpectatedSubStrategy) |
| BaseEntity.get_radiationLevel | not vanilla's `triggers` walk + parent TransformPoint; `cachedUnderground` unsettable |
| BasePlayer.get_IsAdmin | core-player3#1219 fails: vanilla records no nested HasPlayerFlag (inlined) |
| BasePlayer.get_IsBot | 2 skips: saveless BasePlayer#3572 node |
| BaseNetworkable.set_limitNetworking | skip: static `RoomOcclusionDelivery.deliveryLevel` unsettable |
| BaseCombatEntity.get_SecondsSinceAttacked | vanilla calls `get_isServer` on `this`; ours' is_server takes no entity |

## ResetState and the core tail (not done)

- BaseEntity.ResetState (`entity/networkable_port.rs::base_entity_reset_state`, untagged): holes
  `parentEntity = default`, `ResetSyncVars()` (40 generated overrides, each class's sync-var
  fields), `LookupPrefab()`, `_spawnable = null`, the Components loop. Not bounded: needs ours'
  sync-var state per class. Only caller is BaseNetworkable.EntityDestroy (pooling); no vectors.
- Ready queue, owner `-` (`task port:queue -- --ready --top 2000`; there is no `core` system name):
  - BaseMountable.GetMounted: fix-wire-vehicles owns it.
  - ValidBounds.IsInsideOuterBounds: needs `worldBounds` (scene value, not extracted; ours' inner check
    skips it too). Only reached for tutorial network groups.
  - GameObjectRef.GetEntity, BaseEntity.get_Components: GameObject/component refs ours doesn't
    hold (ScriptableRef-style blocker, unconfirmed).
  - PlayerLoot.AddContainer: `containers` list + `onDirty` callback + ProcessMissionEvent(OPEN_STORAGE);
    ours' loot panel keeps a source, not a container list: a behaviour rewrite of loot/panel.rs.

## Candidate triage (control run)

| blocker | tags |
|---|---|
| property tag named without get_/set_ (retagged) | get_IsAdmin, get_IsBot, get_SecondsSinceAttacked, set_limitNetworking, get_InGesture, get_IsBeingSpectated, get_radiationLevel |
| `basePlayer.heldEntity` not rebuilt by Load (bench shim `vector/scope.rs::hold_active_item`) | GetActiveShield, GetModifiersMovementMultiplier, GetThreatLevel, IsRagdolling, IsRelaxed, get_displayName, SetLightsOn, GetHeldEntity |
| SleepingBag Load reads only `saved::Disk` (storage only): deployer, name, compass, favourite lost | get_favourite, get_showOnCompass |
| customColour (`simpleUint`) neither loaded nor saved | get_customColour |
| TODO(exact) body | GetHeldEntity, GetActiveShield, IsBuildingBlockedBy*, get_InGesture, get_IsBeingSpectated |
| unmodelled vanilla state (keeps skipping) | changedCount (SetFlagLocal, OnFlagsChanged), cachedEntity/VehicleBuildingPrivilege*, blockHeldInputTimer, gestureFinishedTime, cachedUnderground, FpShelterDefault, RoomOcclusionDelivery.deliveryLevel |
| ours' callee sequence differs | SetHealth (13 OnHealthChanged overrides to dispatch), OnPhysicsNeighbourChanged |
| unported callee (a pass would be luck) | GetMaxSpeed, IsSwimming: `swimmingState` (ServerPreFinalize's per-tick EvaluateSwimming) isn't kept |
| ours' value differs | PivotPoint/ServerWorldPosition (child's parent not in the graph), GetThreatLevel cachedThreatLevel |
| lossy save rotation | GetNetworkRotation/set_ServerRotation: see below |

GetNetworkRotation: the save holds `eulerAngles` only, many-to-one (quats y 3ec3ef15 and 3ec3ef14, same
w, both give eulerAngles.y 4233ffff). Not euler order, not f32 vs f64 (same bits). 3578#1 passes with
`rsf_physics::math::unity::normalize_on_store` after Euler; 3578#2 can't from any Euler spelling (its
rotation came from placement). Needs ours' Transform to keep the quaternion.
| signature | HandleFlagsUpdateMode (`mode` arg) |

## Round-8 recapture items (capture gaps, not ours)

- Neighbour-less block: BuildingBlock get_modelState/get_customColour/healthFraction vectors hold one
  block; ours' load-time UpdateSkin resolves model 0 without the neighbours vanilla had (model 2).
- Player-less weapon: BaseProjectile AmmoFraction/TopUpAmmo/SetLightsOn hold the gun without its owner; ours
  rehydrates a held entity's Magazine only with its parent present (`persist/rehydrate.rs::held`).
- Saveless nodes: HackableLockedCrate#3146/#3243 and BasePlayer#3572 recorded with no save and no
  prefabID (IsDebugging, get_isClient/isServer, GetParentEntity, SupportsServerOcclusion,
  ShouldInheritNetworkGroup, get_IsBot): nothing to build.
- A child's parent node (PivotPoint, ServerWorldPosition), as round 6 noted.
- Ours, not a capture gap: keep each Transform's quaternion (spawn/placement), read by
  GetNetworkRotation. Unblocks 2 skip-only tags: BaseNetworkable.GetNetworkRotation,
  BaseEntity.set_ServerRotation (the only rotation files among the 43 candidates).
