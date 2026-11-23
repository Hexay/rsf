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

## Candidate triage (control run)

| blocker | tags |
|---|---|
| property tag named without get_/set_ (retagged) | get_IsAdmin, get_IsBot, get_SecondsSinceAttacked, set_limitNetworking, get_InGesture, get_IsBeingSpectated, get_radiationLevel |
| `basePlayer.heldEntity` not rebuilt by Load (bench shim `vector/scope.rs::hold_active_item`) | GetActiveShield, GetModifiersMovementMultiplier, GetThreatLevel, IsRagdolling, IsRelaxed, get_displayName, SetLightsOn, GetHeldEntity |
| SleepingBag Load reads only `saved::Disk` (storage only): deployer, name, compass, favourite lost | get_favourite, get_showOnCompass |
| customColour (`simpleUint`) neither loaded nor saved | get_customColour |
| TODO(exact) body | GetHeldEntity, GetActiveShield, IsBuildingBlockedBy*, get_InGesture, get_IsBeingSpectated |
| unmodelled vanilla state (keeps skipping) | changedCount (SetFlagLocal, OnFlagsChanged), cachedEntity/VehicleBuildingPrivilege*, blockHeldInputTimer, gestureFinishedTime, cachedUnderground, FpShelterDefault, RoomOcclusionDelivery.deliveryLevel |
| ours' callee sequence differs | Heal/SetHealth (OnHealthChanged), GetMaxSpeed (EvaluateSwimming), SetLightsOn (HeldEntity.LightsOn), OnPhysicsNeighbourChanged |
| ours' value differs | PivotPoint/ServerWorldPosition (child's parent not in the graph), GetNetworkRotation/set_ServerRotation (1 ulp: euler round trip), GetThreatLevel cachedThreatLevel |
| signature | HandleFlagsUpdateMode (`mode` arg) |

## Round-8 recapture items (capture gaps, not ours)

- Neighbour-less block: BuildingBlock get_modelState/get_customColour/healthFraction vectors hold one
  block; ours' load-time UpdateSkin resolves model 0 without the neighbours vanilla had (model 2).
- Player-less weapon: BaseProjectile AmmoFraction/TopUpAmmo hold the gun without its owner; ours
  rehydrates a held entity's Magazine only with its parent present (`persist/rehydrate.rs::held`).
- Saveless nodes: HackableLockedCrate#3146/#3243 and BasePlayer#3572 recorded with no save and no
  prefabID (IsDebugging, get_isClient/isServer, GetParentEntity, SupportsServerOcclusion,
  ShouldInheritNetworkGroup, get_IsBot): nothing to build.
- A child's parent node (PivotPoint, ServerWorldPosition), as round 6 noted.
