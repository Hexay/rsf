# replay — how it works

Reference for docs/net/REPLAY.md (read its § Which tool first).

## How it works

- **Session** (`plan.rs`): capdiff's session cut (`capdiff::session`, RustRelay-fake attribution).
  A *life* runs from a FinishLoading to the player's first wounded/dead snapshot, the next spawn,
  or the disconnect. Its spawn is RespawnAt's snapshot (position) and EnterGame's
  ForceViewAnglesTo (yaw). Each life replays against a fresh server. A *dead* life is a rejoin
  whose own snapshot before FinishLoading is dead (the user died, left, and vanilla's
  `SpawnNewPlayer` kept the new player dead: it had a previous life): no RespawnAt, it runs to the
  next spawn (the `respawn` the client types).
- **Spawn alignment**: ticks carry absolute positions, so the server starts with
  `+rsf.spawnpoint x,y,z,yaw` (every spawn exactly there; docs/server/SERVER.md).
- **Handshake** (`client.rs`, shared by both modes; real time over `drive.rs`): a raw rsf-raknet connection (`rsf_client::conn`) answers
  RequestUserInformation with vanilla's own GiveUserInformation (same SteamID; the server runs
  DevAuth) and Approved with vanilla's Ready. The join RPCs between Ready and the first
  FinishLoading follow at their offsets from our Ready.
- **Timing**: a life's client packets go out at `our FinishLoading + (t − vanilla FinishLoading)`,
  ticks included; responses are collected for 3 s after the last one. An admin session needs
  the user's auth level passed (`--server "+moderatorid <steamid>"`; replays keep ServerUsers in memory, `+rsf.cfgdir none`).
- **Server-console commands** (`inject.rs`, `--server-log <vanilla server.log>`): gives and
  `decay.*` sets typed at vanilla's console (or sent over web RCON) are in no client packet.
  Each `[ServerVar] giving` line is timed by vanilla's matching `note.inv` and re-sent as the
  client's `inventory.giveid` (a client-asked give is skipped); a `decay.*` set rides next to the
  give logged beside it. Needs the moderator flag above.
- **Id remapping** (`remap.rs`, `view.rs`, `rewrite.rs`): both sides' server packets build a view
  (entities with prefab and position, the own player, its containers and items). Saved world
  entities and the pinned runtime world (below) keep their uid; the own player, containers, items
  and held entities map by role (container, slot, itemid; else the same itemid in that container,
  else anywhere — a look-alike that is not kept, so the uid moves to the exact item once ours has
  sent it: a give ours has not yet told the client about); other runtime entities (hotspots,
  markers) by prefab and nearest position (≤ 2 m; a parented one, e.g. a code lock at its box's
  local zero, only among children of its mapped parent), dropped items also by itemid and amount
  (≤ 8 m: ours has no item physics). Rewritten: the RPC target, PlayerAttack/OnProjectileAttack
  `hitID`/parents, MoveItem item + container, ItemCmd item, the tick's `activeItem`/`parentID`,
  the id of an `entid <verb> <id>` console line (a bot killing what it `entity.spawn`ed).
  Ticks are decoded against vanilla's delta stream and re-encoded against ours. Ids nothing
  matches are sent unchanged and reported with ours' nearest same-prefab distance.
- **Pins** (`life<N>-pins.json`, server `+rsf.pins`; `--pins false` replays without) — what vanilla
  rolled with `UnityEngine.Random`, so the real client's aim lands on something:
  - `spots` (`pins.rs`): each next ore hotspot and tree X marker per owner in spawn order; the
    server uses them where vanilla rolls dice and only compares where the spot is computed (the
    first, ray-cast hotspot).
  - `world` (`world.rs`): every root non-player entity of vanilla's stream up to the life's end
    that the .sav lacks and that is alive at the life's start or appears during it — collectibles,
    barrels, crates, ore and trees its SpawnHandler placed. An entity is *fresh* (`at`, seconds
    after FinishLoading) when its uid exceeds every uid seen before and either no GroupEnter came
    in the 2 s before (vanilla's ids only grow; group snapshots trail a GroupEnter) or it exceeds
    every saved uid, or when its first snapshot lacked the `worldItem` a later one has
    (`ItemPickup.Spawn` sends before `InitializeItem`). Entities a replayed client's
    `entity.spawn` reply names in the life are left out: ours spawns them from the command. The
    server (`populate::pinned`) spawns the ones whose prefab a run
    population has (or that are animals or `ItemPickup`s: monument keycards), with vanilla's uid, at
    startup or `at` after its first player is in game (each frame, so a pin's contents take the
    uids after it as vanilla's), and runs no population fill or tick of its own. Uid sequence (vanilla:
    entities and items share `Net.sv.TakeUID`; `entity::NetIds`): the counter starts at the
    newest boot pin's uid or the window's `uid_base` (the start mark's `uid`, vanilla's
    `GetLastUIDGiven`; tap marks carry it since 2026-11-04, older captures have none); the uids
    of placeable pins are reserved (ours takes past them), and so are fresh pins of what ours
    never spawns at runtime (`entity::id_pins`: skipped populations' prefabs, metal detector
    sources, grazed grass when the capture has no HerdTap records); a boot pin's own containers and items
    take uid+1… as vanilla's did (`NetIds::rebase`). Fresh pins ours makes itself (shells,
    corpses, drops, foundations) are not reserved. With a `uid_base`: a pin past it is never a
    boot pin (`world::runtime_world_since`); NPC pins rewind the counter after boot placement;
    map markers vanilla made before the window are made under `NetIds::aside` (ids ≥ 2^40), as
    are the ids `ServerInit` takes for a loaded entity (`id_pins::take_for_loaded`);
    unseen root spawns (depth-0 `GameManager.CreateEntity` in `probe.jsonl`, e.g. a loot barrel
    respawning out of sight) are added as pins (`probe_spawns`), and so are unseen Gen2 animals
    (SpawnHandler's population tick) from the tap `spawn` record posed by their first `gen2_state`
    (`tap_spawns`), and trees known only from `CLIENT_TreeSpawned`, posed by the end save
    (`tree_pins`). Not an island's own: the deep sea's opening spawns them with their island, whose prefab,
    place and yaw are the end save's (`deep_sea`, also cities and ghost ships).
    Unseen tunnel and underwater dwellers (`NPCSpawner.LateSpawn`, once the navmesh is built), junk pile and
    roaming scientists are not spawned, as no record has their pose or draws: only their ids are reserved
    (`unseen_ids`), as many as their loadouts take (`loadout::spawn_ids`, in the jungle `jungle::kit_ids` more).
    Pinned, not ported: each
    `entity.spawn` line takes the id vanilla's reply named for it (`spawn_ids`, `spawn_ids.rs`;
    `NetIds::take_next_as`, which passes over ours' own takes when it steps back; reserved from
    the start, so ours' counter running ahead can't give it away), so whatever
    ours allocated differently before a bot's spawn, the spawned root and every pin keyed by its
    id line up. Likewise a DoPlace takes the uid of the nearest unclaimed fresh world pin of
    its prefab within 0.5 m (`id_pins::before_place`): vanilla's entity of the same placement.
    Other unported allocations still shift the ids after them until the next spawn line,
    placement or placed pin. A ridden gun's `SendAimDir` runs at vanilla's
    `client_receiveaimdir` times (`ballista_sends`): its invoke jitter is seeded by net id;
  `OnPlayerMounted`'s own send is left out (`aim_ticks::sends`), as ours sends it at its mount.
    Saving follows vanilla's `enableSaving`: a pin `unsaved` (alive
    at boot with a uid below the .sav's newest, so alive when it was written yet absent) or loot /
    an `ItemPickup` no population has (SpawnGroup spawns: radtown, junkpile contents) leaves the
    save list (`save_list::disable_saving`); prefab-level flags come from truth `unsaved.json`.
    Pin `held` (`probe_held.rs`): an unsaved container's contents are not in the save but its
    items' held entities can be (a junkpile crate's pager); the saved uids its probed `Kill`
    cascade took down die with it (`loot::unsaved_held`).
  - `gone`: saved uids vanilla destroyed before the life (an earlier life's pickups, felled
    trees), killed at startup. With `--save-end`, uids vanilla's end save still holds are left
    out (`multi_pins::spare_survivors`): that `EntityDestroy` was a subscriber leave (held
    entities of a dead bot's items in its backpack), not a kill. Not the save time: a window's
    save can precede its start mark, and a kill can land in between (hunt-9 s39's grazed grass).
  - `gives` (`pins::gives`): per client action on a node — a PlayerAttack's `hitID`, a Pickup's
    target — vanilla's `note.inv` (itemid, amount) until the next action. The server pops one per
    such RPC (`gather::pins::begin_action`) and decides its coin flips from it: the dispenser's
    `f < 1` coin and each `RandomItemDispenser` chance are won iff vanilla gave exactly that item
    and amount in that action.
  - `lookups` / `despawns` (`pins.rs` → `gather::stream_pins`, matched on the pins' clock,
    `populate::pinned::clock`): every impact particle and decal vanilla sent, with its time — the
    server's `EffectDictionary.LookupEffect` takes the recorded variant nearest its own time
    (±0.1 s) among the folder's members, unless the recording has `draws` for that site; and every
    fresh entity vanilla destroyed in the life (prefab, spawn position, lifetime) — a dropped item's
    `IdleDestroy` or a debris' `RemoveCorpse` matching it (≤ 1 m, ±1 s) runs on vanilla's lifetime
    when that is at least the nominal timer.
  - `draws` (`draws.rs`, a new water well shop's orders `vending_draws.rs`; captures with `rand.jsonl`, docs/net/TAP-CLOCKS.md): site → vanilla's
    `Random.State` `[s0, s1]` per call of a curated method in the life, same-site descendants
    dropped (a recursing `LootSpawn.SpawnIntoContainer` is one call). A refreshing container's
    `SpawnLoot` call and its descendants are tagged with the container (ClockTap's `loot` record
    just before it; `clock_ticks.draw_tags`): a tagged call opens only in ours' `SpawnLoot` of that
    container (`rand::with_scope`), so a container ours lacks (s22's unnetworked 30438) leaves its
    calls unused instead of handing them to the next one. `EffectDictionary.LookupEffect` calls are
    tagged with the entity their effect was sent on (`impact_tags.rs`). Ported code draws through
    `rsf_server::rand` (`rand::range(world, "Type.Method", a, b)`, `take`/`put` for functions
    that take a generator): a pinned site re-runs Unity's xorshift128 from `s0` — bit-exact,
    checked against vanilla's calibration block (`tests/server/unit/rand_unity.rs`) — and opens the next
    call once the generator reaches `s1`; vanilla's one global stream is followed by jumping a
    call to the last pinned draw's state when that lies ahead on its path (nested sites). Unpinned
    sites, and every pre-rand capture, draw from the site's own `SimRng` stream, seeded from the
    site name (`rand::SimStreams`): a draw added at one site can't shift another site's; the
    per-feature pins above still apply to those.
  - `animals` (`animals.rs`): each animal's poses, viewer losses, animation RPCs and the bites
    that landed, replayed by `animal::puppet` — docs/server/ANIMALS.md. With `hold_clock` the
    puppets start on the pins' clock (`populate::pinned::start_clock`), not at the first
    FinishLoading: a window's rejoins took ~0.5 s, which every bite landed late by.
  - `start_health` (`plan::spawn_health`, per userid): each `RespawnAt`'s health, vanilla's
    `StartHealth` roll (`Random.Range(50, 60)`; unpinned, ours rolls its own).
  - `wounded_before` (`wounds.rs`, several sessions): a user vanilla killed outright before any
    wound or respawn in the window was wounded within `server.rewounddelay` before the save
    (`lastWoundedStartTime` is not saved); the pin puts that wound 59.5 s before the death on
    the pins' clock (`combat::pins`), forgotten at the next respawn.
  - `saved_wounds` (`wounds.rs`, per userid): a user whose first own snapshot in the window is
    wounded (the save held the wound; its `WoundingTick` invoke and `woundedDuration` are not
    saved) gets that wound's end, the first snapshot without the flag, on the pins' clock: ours
    runs the concluding tick (recovery roll or death) then (`combat::pins::resume_saved_wounds`).
    Not a wound a hit's death ended (`Client_SetJustAttacked` in that frame): the hit's pin ends it.
    With vanilla's probes, a user no snapshot shows (a sleeper whose owner was away: hunt-15
    s23) gets its player's concluding `WoundingTick` (`CalculateRecoveryChance` at depth 1) when
    that is the player's first wound end in the window (`wounds::pin_probed`).
  - `npc_hits` (`npc_hits.rs`, several sessions): each `DirectionalDamage` on a replayed player
    whose recorded initiator is a player-type NPC (scarecrow, scientist: AI the server does not
    run). The capture names it: `Hurt` calls the attacker's `MarkHostileFor`, whose
    `SetHostileLength` precedes the victim's `Client_SetJustAttacked` and `DirectionalDamage`
    (`npc_hits::initiators`). Fire, turrets, SAM sites and `kill` send none, and ours simulates them.
    Pinned: time, user, type, the amount after `ScaleDamage` (the health the owner's
    `UpdateMetabolism` just before showed gone: `hit_health.rs`), where a gun hit landed (the Flesh
    `ImpactEffect` after it: `PointEnd`, which picks the flinch), the NPC's `displayName (userID)` (`killer`: the death line names it); the server
    lands it as an unprotected, weaponless `OnAttacked` (`combat::npc_hits`; an NPC's melee
    `HitInfo` has no `WeaponPrefab`, so its lethal Slash kills outright, as vanilla's did), a
    Slash followed by `ServerUse_Strike`'s Flesh `ImpactEffect`. A hit an animal's `bites` pin
    also claims (both within range) lands once (`split_with_bites`): a Bite is the animal's,
    anything else the NPC's — it landed twice before (batch-2: bears beside the scarecrow).
    A god player gets no `DirectionalDamage`: its `TakeDamageHit` within 0.3 s of a nearby NPC's
    `Signal.Attack` swing is that NPC's strike (Slash from its last pose; the amount is unread), which
    the bite claimed for it gives way to (coverage r20-r22: a scarecrow's strikes landed as chicken bites).
    The wire misses hits by a shooter never networked to the target (hunt-13 s9, s32): with
    vanilla's probes, `probe_npc_hits.rs` adds each `BasePlayer.Hurt` whose `MarkHostileFor`
    names a player-type NPC the wire showed and no wire hit within 0.06 s stands for (its
    post-`ScaleDamage` total and majority type; no Explosion), and `probe_npc_shots.rs` each gun hit
    whose `Hurt` found the player immortal (`IsImmortalTo`: god, or just wounded).
    An Explosion hit within 0.1 s of a pinned `npc_throws` grenade's boom by the same NPC is
    dropped: ours' replayed grenade lands its own blast (hunt-11 s15: players hit twice).
    The NPC itself is spawned and puppeted from the `npcs` pins below.
  - `npcs` (`npcs.rs`): each unsaved player-type NPC's snapshot, children, poses, state-changing
    snapshots and AI RPCs (`Signal.Attack` swings), replayed by `animal::puppet`; what hits it,
    its death and corpse are ours — docs/server/NPCS.md. One the tap's `spawn` record puts inside the
    window (`at`) is placed then, not at the start (`puppet::late`).
  - `npc_throws` (`npc_throws.rs`): grenades the NPCs' AI threw — vanilla's uid, first pose and
    group, flight and explosion time; the fuse draw, blast and damage are ours (docs/server/NPCS.md).
  - `npc_shots` (`probe_npc_shots.rs`, from vanilla's probes): each AI gunshot
    (`BaseProjectile.ServerUse`'s forced `CreateProjectileEffectClientside`) — gun, effect pose,
    seed, distance, the trace origin, the accepted hits (each `IsVisible(eyes, point, 300)`) and
    their damage scale; damage and effects are ours (docs/server/NPCS.md).
  - `fireballs` (`fire.rs`), `bodies` + `fixed_grid` + `game_lag` (`bodies.rs`): fireball
    rest/first `Think` and lifetime; the falls of explosives knocked loose after their first
    contact, vanilla's `FixedUpdate` phase per body and the game time its hitches lost —
    docs/server/COMBAT-FIRE.md, docs/server/COMBAT.md § Explosives.
  - `bradley` (`probe_bradley.rs`, from vanilla's probes): the window's `BradleyAPC.FixedUpdate`
    / `LateUpdate` pose records as recorded, played by the hull (docs/server/BRADLEY.md § Pins).
  - `inventory_ticks` (`ticks.rs`): when vanilla's `InventoryUpdate` invoke ran (its
    `note.craft_start`/`craft_done` and own `UpdatedItemContainer`s no client packet caused); the
    server's next run snaps to the recorded one within half a period (`entity::inventory`), as the
    invoke's period is `0.1 × Random.Range(0.99, 1.01)` per wake and server hitches shift it.
    `inventory_periods` (`_by_user`): per wake, its first run and the repeat its runs fit
    (`ticks::inventory_period`: ≥ 5 runs over ≥ 20 s within 25 ms of one grid, every other
    repeat twice as spread); the server runs on it (else 0.1). It decides the containers' saved
    `temperature` (the last run's hour): held-loot-s39 went from 26–27 ulps to exact. A capture
    with ClockTap's `inventory` record (every run's `tt`, per SteamID; tools/tap
    InventoryClockTap.cs) pins each run exactly instead (`ClockPins::next_inventory_run`).
  - `impacts` (`impacts.rs` → `gather::stream_pins`): each fresh dropped item's spawn and its
    `PhysImpact` signals (time, argument); a dropped item of ours matching it (prefab, ±0.5 s,
    ≤ 1 m, or ≤ 4 m holding the same `itemid`: a spill's scatter) sends exactly those — its tumbles and pile-ups are no sphere's
    (docs/server/METABOLISM.md § Dropped items).
  - `merges` (`merges.rs`): each `DroppedItem.OnDroppedOn` — a `generic_world` destroy followed
    in the same frame (≤ 5 ms, no other destroy between) by `stack.world.fx` on the stack it
    joined: time, both vanilla uids and whether each is fresh (an `impacts` body) or saved. The
    server merges ours at that time in place of its contacts (docs/server/METABOLISM.md).
  - `missions` (`missions.rs`, several sessions): the first `Client_ReceiveValidMissionStates`
    as `[provider, mission, canAccept]` rows: the state of missions whose validity needs the world
    (position generators, deep-sea objectives), or the whole list without a truth missions.json
    (`notify::missions`, docs/server/SERVER-NET.md § Missions).
  - `hack_ticks` (`hack_ticks.rs`, several sessions): per crate uid, each `UpdateHackProgress`
    broadcast of vanilla's 1 s `HackProgress` invoke; the server snaps its own grid to the nearest
    (`loot::hackable`; only runs a client saw are on the wire).
  - `contacts_phase` (`missions.rs`, several sessions): the first
    `CLIENT_RecieveLocalRelationships` on the pins' clock — vanilla's 5 s `SendRelationships`
    phase (docs/server/SERVER-NET.md § Contacts).
  - `ballista_ticks` (`aim_ticks.rs`, the `aim` records of `rand.jsonl`): per rider, each
    `RotateBallista` vanilla's `ServerTick` ran — pins-clock time, its wall-clock `dt` (f32 bits)
    and the rider's `UpdateManualAim` calls before it. A pinned rider's gun drops its own 15 ms
    schedule: ticks run before the next input when vanilla's did, else on their time
    (`vehicle::ballista::tick_pins`), with vanilla's dt.
- **Diff** (`events.rs`, `align.rs`): each non-tick client packet is an action; its window runs
  to the next action or 1.5 s. Keys per side: RPCs (minus per-frame noise), `note.inv` toasts,
  effects, relayed voice (`voice <bytes>(<speaker role>)`), spawns within 12 m (a parented spawn by its root's position, resolved when the root
  first shows up: vanilla may send a crate's marker before the crate), updates of the action's target, destroys (`destroy <prefab>` when
  its spawn was seen), each fresh dropped item's first `EntityPosition` (`position
  generic_world`: networked while it falls; later ones follow rigid-body tumbling; *fresh* = an
  `UpdateItem` within 0.5 s of its first snapshot, `InitializeItem`'s — an item already lying
  there, streamed in by a join or group enter or restored from a save, gets none, and jitters in
  vanilla's PhysX pile while it rests on ours) — with roles (own, held, target, other). Responses landing in the neighbouring window cancel out, and so do those
  shifted anywhere within a burst of actions ≤ 50 ms apart on vanilla's clock (a bot's
  back-to-back gives: vanilla answers them in one frame, ours over several). Over the tick stream,
  own ForcePosition* RPCs on each side, matched within 1 s. The first divergence (action or
  correction) comes with our server's log lines from that window; enforced-check rejections log
  at debug under target `rsf_server::validate` (melee, AntiHack movement/kicks, pickups, effects).
- **Allow-list** `data/replay-allow.toml`: differences accepted per key (and optionally per
  action), each with a one-line reason; actions whose target is unmapped are shown (`~`), not
  counted.
- **Console replies** (`--console`, `replies.rs`): each action's `ConsoleMessage` replies
  (`ReplyWith`: admin commands, convars) as `reply <text>` keys (one line, bracketed entity ids
  masked), diffed and neighbour-cancelled like the others but kept apart: per action `replies`
  `{command, vanilla, ours, missing, extra}` (`c` in report.txt), a `console replies` line, and in
  a multi report a top-level `console {actions, differ, causes}` (`console <command>
  missing|extra <reply>`). `differ` and `causes` stay what they are without the flag.
  Typical reply diffs: `inventory.giveid` "inventory full?" (inventory state) and unported commands
  (`app.regeneratetoken`, `global.version`, `global.status_sv`, `app.pair`, `cui.endtest`).
  Following parented spawns to their root (above) moves baselines: far children (other players'
  held items, vehicle seats/storage, crate markers, code locks) no longer count as near.
