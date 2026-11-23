# Core handover: Core vectors (round 6)

Index and conventions: research/core-handover.md.

Branch `fix-core-vec` (worktree /srv/agents/work/rf-core-vec). (none) verified 972 → 1029
(`porttags progress --systems --rev 5ddefac5d` vs its base 282946f10).

Method
- Scenarios `data/scenarios/core-*.txt` + `replay probes-gen --vectors <sys> --when '{ prefab, frames }'`
  (new `--when`: a prefab filter keeps world entities' calls out). Capture on a k=24 vanilla clone,
  `vectors` extract, bench; only tags whose every vector passes with 0 skip are kept in data/.
- Gotcha: never probe `BaseNetworkable.get_PrefabName` under a prefab `when` (the filter calls it:
  infinite recursion, the server never finishes).
- This build has no `BaseEntity.SetFlag`; scenarios use `SetFlagLocal`. After `Die` a player tag is
  null: use `rsf.set pl lifestate Dead`.

Pushes
1. 1a47e8c2e (pure): 52 tags' vectors (core-entity/2/3, core-player/2/3, core-held, core-build, core-ore);
   probe-hit fixes: HasParent (no GetParentEntity), HasChild recurses, HasPlayerFlag's static overload
   is [AggressiveInlining] (no nested call), InjureState records, player_state::display_name owned.
2. 5ddefac5d (behaviour, bytes identical on 12 entries): Signage upload check `!msg.player.IsAdmin`.
3. d8de3b2ad (behaviour): base::flags::set/set_local through StartSetFlags/SetFlagLocal (OnFlagsChanged,
   InvalidateNetworkCache). A/B: coverage.json + 2 ours.jsonl (Entities snapshot num). Traced: a puppet
   livestock animal's flag (`livestock/herd.rs::set_networked_flag`, set_local) now drops its cache, so
   the next snapshot goes ordered, as vanilla's SendNetworkUpdate's does (hurt-fire-s33 calf 36642 at
   76.3 s, sja2-firespread-s35 cow 12642 at 5.8 s match vanilla's tap).
4. 2b9540ff5 (pure, bench only): one invoker per shared tag (`vector::pick_invokers`: vanilla-method
   name, then lowest site); 200 shared tags; only vec-vendor#65 moved (skip → its known fail).

Open (not done; next agent)
- Skip-only core vectors (72 tags, not in data/): no invoker (`&self`/`Option<&T>` returns, setters),
  pre fields the bench can't set (`primaryMagazine.capacity`, `PlayerEyes.bodyRotation`, stall timers).
  Scenarios and probe specs stay (core-bag, core-eyes have no kept vectors).
- Capture gap: a child's vector doesn't record its parent node (PivotPoint/ServerWorldPosition on c1).
- Load gaps: buildingBlock.model/customColour, basePlayer.heldEntity, sleepingBag favourite/compass.
- `building::block::set_flag` (16 callers: decay, loot panel, hammer) skips OnFlagsChanged and the
  Restored/io mirrors (StartBeingDemolishable fails on it): move onto StartSetFlags, byte A/B.
- SetHealth → OnHealthChanged hit (13 overrides to check for base calls); GetMaxSpeed → EvaluateSwimming;
  OnPhysicsNeighbourChanged (vanilla records no nested HasPlayerFlag: Mono inlining, not ported).
- Pre-existing: a puppet animal's later snapshots to other connections go ordered where vanilla's are
  cached (sja2-firespread-s35 cow 5.9 s; same on master).
- TriggerParent sleep gate (TriggeredNoclip/HasMovedInLS/movement masks) not landed: exact needs a
  per-trigger LastTriggerWorldPos (a component on the host: byte check) and the trigger GameObject's
  own `transform.position` from truth; the box-centre / per-contact draft was dropped.
- ScriptableRef: blocked — vanilla's uses are null checks on ScriptableObjects; ours stores the data,
  not refs, so there is nothing to port it onto.
