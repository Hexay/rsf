# Animals

`crates/rsf-server/src/animal/`. Vanilla (build 26139947, `Rust.Ai.Gen2/`): BaseNPC2.cs,
State_Dead.cs, State_AnimalBite.cs, BaseCorpse.cs, BaseCombatEntity.cs (OnAttacked overloads,
Hurt, OnDied), BaseEntity.cs (DropCorpse).

Animals are `BaseNPC2` (Bear, PolarBear, Boar, Stag, Wolf2, Chicken, Squirrel, Crabs, Jellyfish …;
Gen1 `BaseNpc` stays deferred). Saved ones are restored like any world entity
(`entity::saved`); a replay's pinned world places the rest (`populate::pinned`, which places
animals although no run population has them — animal populations themselves are not run: there
is no AI to move what they would spawn). With `+rsf.ai` ours' brain (senses, chase, bite,
flee, death through `State_Dead`) runs unpuppeted animals; `+rsf.ai.live 1` drops a replay's
pins for the classes it covers — docs/server/AI.md § Server.

| Piece | Where |
|---|---|
| Damage: `BaseCombatEntity.OnAttacked` → `DoHitNotify` → `Hurt` (their `baseProtection`, `SetJustAttacked`) | generic `combat::hurt` / `combat::structure` (nothing animal-specific; `SenseComponent.NoteAttacker` and `LifeStoryShotHit` are not ported) |
| Death: `FSMComponent.OnDied` keeps the entity for `State_Dead` → `StartRagdoll`: `DropCorpse` at its centre, corpse `parentID`, the animal's `Kill` 0.5 s later | `animal::on_died` (a brained animal: `brain::on_died`, the clip first), `animal::corpse::start_ragdoll` |
| Corpse: `BaseCorpse.ServerInit` (dispenser, `ResetRemovalTime` = `server.corpsedespawn`), `OnAttacked` (gather via `ResourceDispenser.DoGather`, else plain damage → `Kill(Gib)`) | `animal::corpse` (+ `gather::resource::do_gather`, which takes a combat entity's health) |
| Bite: `State_AnimalBite.DoDamage` → `target.OnAttacked(Damage, DamageType, owner)` (`HitInfo.Init`: target position, `PointStart` the attacker's) | `animal::bite` |
| Unseen animal-on-animal bites (no client, no `HitInfo.Init` probe; e.g. an unbrained panther on a rabbit): victim's `SenseComponent.Hurt` draw + the attacker's last `gen2_state` attack on it ≤ 3 s before, species bite | pinned: tools/replay `rand_bites.rs` |
| Eating a corpse: `State_EatFood` → `baseCorpse.Hurt(2.5f)` (Generic, no attacker) | `animal::bite::eat` (when: pinned) |
| Corpse rigidbody: `SetupRigidBody`'s launch draws, the `corpses.json` box, position ticks at 0.1 s | `item_physics::settle` (sphere of the box's middle half extent; PhysX box with `+rsf.physx 1`; a replay pins vanilla's poses, `item_tracks`) |
| Movement, animations, bite timing | pinned: `animal::puppet` |

Not ported here (see AI.md for the brain): mounting; without a brain (`animal::death_clip`)
the running animal's clip and the FSM's tick before it [gap]; SyncVars (`PackedSyncVar`, critters). A `ScientistNPC2`'s `LootableCorpse` and its
`LootSpawnSlots`, a horse's `HorseCorpse`: `animal::lootable_corpse`.

## Pins (`rsf.pins` → `animals`)

`animal::puppet` also runs the player-type NPCs' pins (`npcs`, docs/server/NPCS.md): same
events, plus their later snapshots; their children follow their group.

Vanilla's animal AI rolls with `UnityEngine.Random` on a navmesh we lack, so a replay pins what
it did (`tools/replay/src/animals.rs` → `animal::pins`), on a clock that starts at the first
player's FinishLoading (`puppet::on_enter_game`); each pending pin time but an `EntityPosition`
step is a loop deadline (`Sim::next_deadline`), so they land on vanilla's timeline, not the 16 Hz
Network rate (vanilla's frames are finer: at the Network rate ~70 ms of lag pushed montage RPCs
across action windows).

- `pins[]` per animal uid (`assets/rust.ai/agents/*`, corpses excluded):
  - `start`: its pose and group at FinishLoading if a viewer saw it then, else it hides;
  - `track`: every later pose — an `Entities` snapshot (with its group: the animal switches to
    it, `SendNetworkUpdate`) or an `EntityPosition` (`SendNetworkUpdate_Position`);
  - `leaves`: vanilla `EntityDestroy`s of it (its group switch away from the viewer) → it hides;
  - `rpcs`: its `CL_*` animation RPCs, re-sent to its group.
  Hidden = `limitNetworking` in Limbo (no viewer); the next pose brings it back into a group. One
  spawned inside the window stands at its first `gen2_state` entry's pose and follows its entries, group included,
  until its track begins (`animal::shadow`); between two entries, `unseen`: vanilla's `GroupChange`s of it nobody received,
  in their own frame. They are input, like its position (the group is where it stood), and never judged: no check reads
  a row without a recipient (`session::cut`, `sendcounts::count`, `det::sends`). One a viewer received is left to ours.
  A player's own `GroupLeave` of the animal's group only marks it unseen for `start`.
  Once the track is spent, a Gen2 puppet moves silently to each later `gen2_state` entry's pose
  (captures since fix-ai5; `animal::shadow`), so live brains still see e.g. a wolf out of view.
- `bites[]`: landed bites `{t, attacker, target (0 = the player), damage, damage_type}`. On the
  player they are its `DirectionalDamage` (attacker = the animal nearest `PointStart`, ≤ 3 m;
  damage = the RPC's amount, i.e. after the player's protection — exact for a naked player). A
  sleeper's is a send nobody received, `target` 0 with its `userid` if it is a replayed player. An
  immortal (`global.god`) player's `Hurt` returns before `DirectionalDamage`, but `OnAttacked`
  still sends `TakeDamageHit` and a flinch: a lone `TakeDamageHit` (no `UpdateMetabolism` in
  its frame either: cold damage sends both, hunt-13 s31; no client's hit on the player in the frame, and
  no `HitInfo.Init` probes, which name every bite: `tools/replay/src/bite_evidence.rs`) ≤ 1 s after an animal's
  `CL_PlayMontage*` is that animal's bite, unless a wolf stands within 6 m of the player's last
  tick (Wolf2's `State_Attack` plays no montage: `animals::immortal_biter`)
  (damage: the species' bite seen elsewhere, else
  `State_AnimalBite.Damage`'s default 20 — immaterial to an immortal target); on
  another animal a `Client_SetJustAttacked` no client attack on it explains (≤ 1 s), attacker = the
  nearest other animal (≤ 4 m), damage = the species' `State_AnimalBite.Damage` (bear 35, wolf2
  30, panther 60, crocodile 40: vanilla's `HitInfo.Init` probes, botfarm hunt-1; FSM data is not
  in the truth dump), else its bite on the player elsewhere in the session (none known: not
  pinned). With vanilla's `probe.jsonl` beside a multi-session capture, Bite and Blunt hits
  (the Blunt 15 some species hit with) come from its `HitInfo.Init` records instead, the
  players' too (`tools/replay/src/probe_bites.rs`; player = the userid most of its `BasePlayer.*`
  records carry, `probes::player_users`): exact attacker and pre-armor damage, bites before a
  player's FinishLoading included (hunt-9 s25: one missed bite left ours bleeding where vanilla
  went down on the next). A wire hit stays when it isn't Bite/Blunt (scientists' bullets: unless
  a probed NPC hit of its type stands for it, `probe_npc_hits::pin`, hunt-15 s23) or its
  attacker never bites in the probes (a siege tower's `TriggerHurtNotChild`), and all of them
  when the probes lack `HitInfo.Init` (siege-wire). A bear trap's or landmine's hit on a player is
  not pinned: ours springs them itself (`own_traps.rs`). They include fights no bot saw
  (`Client_SetJustAttacked` reaches only the target's group). Fights between animals that are
  in neither the save nor the pins (no viewer ever saw them) are logged and skipped.
- `+rsf.ai.live` keeps pinned swimmers (jellyfish, sea turtle) puppets: their window-start state
  (e.g. Deactivate) isn't seeded, so a live one misses vanilla's wake (ai15-wolfpack 12671/12672: 87
  `Entities` sends, ours 4). In a pinned replay an unpinned swimmer gets no brain either (it stays put,
  as vanilla's asleep one; ai12-hunt jellyfish 12664). Det runs (no pins) drive them live.
- `+rsf.ai.live` keeps pinned critters (rabbit, squirrel, crabs) puppets, pins and bites: in
  windows ours' CritterAnimalFSM does not yet wake/roam as vanilla's (ai5-roam/ai8-roam2 rabbit
  12668), and a lone `TakeDamageHit` after a critter's montage (ai8-hunt 12668, t 6.23/6.30;
  source unidentified, CritterAnimalFSM has no attack) is pinned on it. Unpinned critters run
  their brain. npc44 (critters live): ai5-roam passes at its ratchet, ai8-roam2/ai8-hunt worse.
  `HasCloseConnections` counts only the subscribers of the point's grid cell
  (`entity/close_connections.rs`; npc45): with critters live, ai5-roam's 12668 wakes at t 10.33
  (vanilla ~10.2, was 5.3), ai5-roam state≠ 50<51, but ai8-roam2 38>33 and ai8-hunt differ
  10>9 stay, so the pin stays. A pinned critter with no start pose hides in Limbo until its
  first step (tool5 r1: group 1 vs vanilla's grid cell until t 5.44): a pin artifact.
- A restored brain whose last state before the save is `WaitForNavMesh` keeps
  `IsNavmeshReady` false until its recorded next state (`restore.rs` `nav_ready`; none recorded:
  never): vanilla's async navmesh build finishes mid-window (ai5-roam's critters at tt 20.87,
  window t 4.7), which no save holds.
- A save-loaded livestock's agent keeps the owner at its saved pose (`Agent::loaded`):
  `SaveRestore.Load` spawns before the navmesh loads, and `RebindAgentsAfterNavmeshSwap` samples
  only the nav position, so the first sync waits for a move (livestock-firstsnap-r4's sheep 12677:
  saved y 12.780249, ours' sampled 12.793173 was an extra send).
- `eggs[]` (`tools/replay/src/eggs.rs` → `animal::chicken`): `Chicken.CheckEggDrop`
  (`InvokeRandomized(30, 30, 15)`, `Random.Range(0, 100) > 50`, a connection within 100 m) lays
  `{t, itemid, pos, rest}`: a fresh `generic_world` whose first position comes in its spawn's
  frame (`DropAtRest`, docs/server/METABOLISM.md). Ours spawns it there (`SpawnEgg`). The live
  invoke is not ported (saved chickens lay nothing outside a replay). Botfarm hunt-5: 146 of the
  ~170 fresh drops ours lacked were eggs.
- Eats (`State_EatFood`: `corpse.Hurt(2.5)` each loop, no attacker, Generic) come from the same
  probes as bites with `attacker` 0 and `pos` = the corpse's position (`animal::bite::eat`): the
  pinned id when it names a corpse from the save, else the corpse nearest `pos` (≤ 3 m: ours have
  no ragdoll physics). A corpse that died before the window's save is missing (hunt-2 s16's boar).
  A `DirectionalDamage` of type Suicide (`kill`) is never a bite. A hit (`DirectionalDamage` or a lone `TakeDamageHit`) with a
  Flesh impact at the player's local (0, 1, 0) and no normal in the same frame is a vehicle's
  `TriggerHurtNotChild` (docs/server/VEHICLES.md), not a bite, whatever animal stands near. Nor is
  one in the frame of a `CLIENT_FireGun` ending within 3 m of the player: a Bradley's gun, which the
  server runs (r30: a god player's coax hits landed twice).

## Livestock (`livestock/`)

`LivestockAnimal` (cows, sheep, calves, lambs) runs an FSM (`LivestockAnimalFSM`, ~40 states)
that wanders, grazes, rests and breeds on `UnityEngine.Random`, senses and the navmesh, also
where no client sees it: an unwatched herd moves tens of metres a minute and flips its flags.
**Ours has no herd behaviour.** Live, an animal stands where it loaded. Replays pin the FSM's
decisions, which tools/tap `HerdTap.cs` records as they happen (`rsf.pins` `clock_ticks`,
docs/net/TAP.md); seen animals stay with `animal::puppet` (§ Pins).

| Part | Status |
|------|--------|
| Wander/graze/rest/breed decisions, movement, rotation | **pinned**: `herd_state` (each FSM state entry with the pose then) steps the animal there (`herd::enter_state`; a puppet takes the pose unsent: its last snapshot can be older); the navmesh walk between is not ported |
| Attacks on animals: `State_ShovingAttack` (Kick, KickBehind) / `State_AttackWithTracking` (Headbutt) `DoDamage`, invoked `Delay`/`damageDelay` + 0.1 s after the entry, cancelled by the next | ported (`livestock::kick`; truth gen2.json fields): ours' port decides hit or miss; **pinned** input `herd_blow` (the senses' target; a puppet victim's server pose, its track being the client's; captures before fix-gen2fsm5 have none and land no blow); a player target is a pinned bite (§ Pins). Assumptions: pins.toml `clock_ticks.herd_blow` |
| Pose in the save: vanilla's save cache, rebuilt at a save only after a `SendNetworkUpdate` (else the loaded pose) | **pinned**: `herd_pose` (each `GetSaveCache` build's pose; captures from 2026-11-08 on) → `livestock::save_pose`, the end save's builds taken at ours' save; older captures save the transform (hunt-12: ~85 sheep / 61 cow end poses mid-walk) |
| FSM flags (Grazing, Sleeping, Mating, Drinking, Resting, Frisky, LyingIn) | **pinned** decision (`herd_flag`), ported setter (`herd::set_flag`: `SetNetworkedFlag`; animation timers not ported) |
| Network-grid group as it moves | ported (`grid_group` after each pinned step) |
| Where/when an overgrazed area appears (`RegisterGraze`, FSM-only) | **pinned**: `overgraze` |
| The area itself: Limbo, `limitNetworking`, `KillMe` 30 min after spawn | ported (`overgrazed::mark_overgrazed`) |
| A loaded area's expiry | ported: 30 min after ours' load (`expire_loaded`); replays pin vanilla's phase (`depleted_kill`: its `ServerInit` time is not in the save) |
| Needs ticks | pinned clock (`needs`, docs/server/PERSISTENCE.md); `TickNeeds` ported; fresh spawns start at `StartingFullness`/1/`StartingHydration` (ported) |
| Troughs and barrels: a grazing animal's fill out of a `HitchTrough` (`TakeTroughFullness`, up to `TroughFullnessCeiling` 0.8), `ConsumeFromBarrel`, fresh shores | ported (`feed`, on our own needs queue and live FSMs); vectors `livestock-feed*`, live tests `livestock_live.rs` |
| Stats panel `RequestAnimalStats` → `OnReceivedAnimalStats` | ported (`stats`, `husbandry`, `genes`) |
| Sync vars (IsMale … LeadingPlayer, Genes): kept in the auto-saved `baseEntity.syncVars` bytes, a change sent as `PackedSyncVar` 0.0333 s later | ported (`sync`) |
| Trust `TrustOf` / `TrustsToHandle` (≥ `trustToLead` 300) | ported from the acquaintances (`trust`) |
| Familiarity: `CreditFamiliarity` (8 slots + probation), `TickFamiliarity` on the needs queue, the `IsLeadable` flag, `SaveFamiliarity` (as the save cache holds it) | ported (`familiarity`); the senses' credit (`OnPlayerSensed`: sense-tick dt, the walked pose) **pinned**: `herd_familiar` (captures from 2026-11-11 on; older ones keep the loaded acquaintances, no forgetting); live, trust never grows. `CopyAcquaintancesTo` ported for growing up (`grow`: GrowIntoAdult's ReplaceWith/TransferStateTo, the age timer's infant branch). Not ported: becoming leadable's `StartAgeTimerIfIdle`, calving's copy, the hurt penalties |
| `Cow.MilkCow` → `TryMilk`: male/infant/dead/not `MilkReady` (Reserved9) refuse; an untrusting cow is grabbed; else `max(1, round(MilkAmount × Yield))` milk (`GiveItem`, `note.inv`), the `MilkEffect`, the cooldown `MilkCooldown / Yield` (`MilkReady` off, `EnableMilking` when it runs out; saved as timer 5, restarted on load) | ported (`milk`) |
| `RPC_Lead` → `TryLead`: the `Leading` flag (Reserved7) + `LeadingPlayer`; the leader stops it; `TickLead` (needs queue) breaks it when the leader is gone, dead, asleep or past `leadBreakDistance` 7; a loaded lead stops | ported (`lead`); the taut lead's leader slowdown (`SlowLeaderWhenTaut`: PlayerModifiers, `UpdateModifiers`) and the mount stash are not |
| `OnGrabbedBy` (untrusted milk/lead: spook, provoke, calf defence) and following the leader | FSM: **pinned** with the herd's decisions |

Livestock flag changes on a seen animal are set unsent: the puppet's pinned snapshot carries
them (`herd::set_networked_flag`). Milking and leading have no vanilla reference yet: no capture
holds a trusted interaction (hunt-1…10, repro, corpus: no milk `note.inv`, no `LeadingPlayer`
sync var); tests/livestock.rs pins the decompile's semantics. A probe needs a script step that
sends an RPC and ours' `livestock.setfamiliarity*` / `readytomilk` (`ConVar.Livestock`, not
ported: `RefreshHusbandryClocks` starts the age timer with `Random.Range`). Hunt-10's
MilkCow/RPC_Lead rows are not these RPCs: bots are strangers, and the missing `update(target)`s
are the snapshots of a bot-spawned cow (`entity.spawn Cow`, s15) whose id ours allocates 10
lower than vanilla's, so its pins (keyed by vanilla's id) never drive it.

Stats gaps: `LivestockSpecies.SaleValueScale` comes from livestockspecies.json (cow 1, sheep 0.6)
and is 1 when that file is absent; not ported: remembered aggressors (`IsSoreAt`),
`TickCondition`'s unsent health, `LivestockHandling` modifiers.

## Replay status

See the commit and docs/net/REPLAY.md. The `client_receiveaimdir(other)` RPCs the allow-list
once blamed on bears are the bandit camp's `NPCAutoTurret` sentries; the many
`signalfromserverex(other)` misses in the M5 session are `PhysImpact` (signal 13) on dropped
`generic_world` items (dropped-item physics), not animals.
