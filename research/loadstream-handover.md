# fix-loadstream handover (2026-12-12)

## Change

- spawn_group/junk.rs `install`: a restored pile's StartTimeout (`JunkPile.StartTimeout`) and
  Spawn's sleeping-bag check (`FacepunchBehaviour.Invoke`) draw pinned (`rand::range`). Draws
  before the start frame's InitState are initial state, pinned from the scenario's own vanilla
  rand records (the det rule). A pile a population spawns (`spawned`) stays unpinned.
- Removed `census::start_dues` and the det-invokes.txt dues fallback (start.rs, event_world test).

## Vanilla's load segment (det-q-mount rand.jsonl)

Split by the InitState(1) states: 9 boot draws (EventSchedule.OnEnable x8, TOD_Animation.Start),
the StartServer reseed, 978 load draws, then the start frame's reseed. rand.jsonl lines without `s1` are clock records (loot,
save_rt), not draws. Regenerate with scratch `loaddraws2.py <ours randlog> <vanilla rand.jsonl>`
(site counts, ours' gens, first parting).

## Port items: load-time state ours doesn't set (count = vanilla's draws in the load segment)

Ours makes none of these draws, so the state each one sets is missing:

- DecayEntity.ServerInit: 391
- MetabolismAttribute.Reset: 52
- PuzzleReset.ResetTimer: 50
- IOEntity.Init: 21
- BasePlayer.RefreshColliderSize: 8
- BuoyancyPoint.Start: 6
- NPCPlayer.ServerInit: 4
- load-time handler ticks: DoTick/JunkPileWater.EnqueueNearPlayersCheck 8, DoTick/BasePlayer.ServerFall 4

Counts are each site's own draws: a tap record spans its nested hooked calls and is written when the
call returns, so a draw belongs to the innermost record holding its state (scratch `loadself.py
<vanilla rand.jsonl> <ours randlog>`; fix-det's tools/randchain.py walks the chain). Counted that
way, ours' AutoTurret.ServerInit (18) and NPCShopKeeper.ServerInit (8) match vanilla, and
BasePlayer.ServerInit has no draws of its own. The load segment has no site-less draws; over the
whole run 8 real draws lack a site (4 untapped InitState reseeds, 4 single unrecorded draws):
fix-det owns them.

Ours' other load draws are pinned and match vanilla's count (TreeEntity.ServerInit 347,
LocalClock.Add 26, BasePlayer.StartHealth 4, NPCPlayer.EquipLoadout 4, JunkPileWater 8, ...).
