# replay — a real client's vanilla session, re-sent to rsf-server

`tools/replay` takes a vanilla tap capture of a real `RustClient.exe` session (docs/corpus/CORPUS.md),
boots rsf-server in-process on loopback with the same map and save, re-sends the client's packets
on the original timeline and diffs our responses against vanilla's, per client action. The
oracle is vanilla's own reply to the exact same input; the first divergence is the bug.

```
task replay -- --life all                       # out/replay/gather/{report.txt,report.json}
cargo run -p replay -- <vanilla tap.jsonl> [--out DIR] [--life N|all] [--until SECONDS]
    [--session first|last|#N|<conn>] [--map F] [--save F] [--truth DIR] [--colliders F|none]
    [--allow data/replay-allow.toml] [--pins false] [--server "+k v …"] [--server-log F] [--fast]
    [--session all|<list>] [--from-mark L] [--to-mark L]     # several sessions: § Several sessions
    [--probes F|none]                                        # function probes: docs/net/PROBES.md
```

**Modes.** `--fast` (the tasks' default; `RT=1` for real time) is lockstep (`fast.rs`): the
server's `Sim` in-process on a virtual clock, no RakNet. Client packets enter as `NetEvent`s at
their due time with a fixed 1 ms one-way delay, the sim steps through every deadline between,
and the capture and log lines are stamped `epoch0 + sim time`, with `epoch0` fixed
(`fast::EPOCH`, passed as `rsf.epoch`; boot lines stamped at it too). It is bit-for-bit
deterministic: two runs of one build write identical reports, captures, logs and pins
(`tools/determinism-check.sh`, or `DETERMINISM=1` on the gate; ~30 s). Gotcha: a wall-clock
`epoch0` moved 6–17 botfarm actions per batch run to run, since unix-second floats round
differently near action boundaries and tick deadlines — keep anything that feeds the sim off
the wall clock, and tie-break HashMap-order picks by id. It is load-independent (run it
alongside builds, or several at once) and takes seconds — against 3–13 min real time, with the
same results (2026-10-27 check: equal everywhere but one M5 door `update` count that real time's
jitter moved). Build it with `--profile sim` (the tasks do): the M5 session replays in ~20 s there
(240 fps frame stepping) vs several minutes in dev. `task gate TAG=x` (`tools/replay-gate.sh`) builds once, runs the four corpus
replays in parallel next to tests and clippy: ~45 s warm after an rsf-server edit, ~20 s with
`REPLAYS_ONLY=1`; then `task regress` (§ Regression set; `NO_REGRESS=1` skips it). A fresh target dir builds the sim profile's dependencies once (~15 min). It does not exercise RakNet (framing, splits,
ordering, resends, the driver's `+rsf.capture` path): run real time for those, and before
trusting a lockstep-only result. Without the flag the tool runs real time (`drive.rs`).

Defaults are build 26139947's data (`out/m2-26139947` world, `rsf_server::config::DEFAULT_*`;
`task replay:new N=1|2` replays the 2026-10-24 sessions). A session from another build passes its
own world, truth, names, colliders and `--server "+rsf.building …"`, as `task replay` does for the
25675327 session. The handshake sends vanilla's GiveUserInformation with our `rsf_net::PROTOCOL`
(2634-era sessions still join); the generated codecs are the current build's (docs/proto/PROTO-PIPELINE.md).

## Which tool

| Question | Tool (section) |
|---|---|
| Which client action first diverges from vanilla, and why did ours reject it? | `replay` report, `rsf_server::validate` lines (§ How it works) |
| Did my change move regress entries? | `regress run <entries>` (§ Regression set) |
| I know where a window diverges: replay only from just before it, over and over? | `regress checkpoint <entry> --at-firstdiv` → `<entry>@<k>`, then `tools/retry.sh <entry>@<k>` (§ Checkpoints) |
| Which master commit made an entry fail? | `tools/regress-bisect.sh` (§ Bisect) |
| Which pin of a failed merge wave moved an entry, and which of its commits? | `tools/wave-attrib.sh` (§ Wave attribution) |
| Entries moved by 1–3 after a change: which draws changed? | `replay randdiff <A> <B>` (§ Draw log) |
| Which vanilla draw sites does ours miss or move? | `replay randdiff <vanilla> <ours>` (§ Draw log) |
| Which entity was taken, spawned, parented, placed or killed differently? | `replay spawndiff` (§ Spawn stream) |
| What is entity X's / a static's value each frame on both sides, and where does it first differ? | `RSF_WATCH='ids=…;prefab=…;statics=…;fields=…'` on repro up/run (and on the replay), then `replay statediff --watch <vanilla dir> <replay out> [--skip …] [--around N --ent id --field path]` (§ Watch) |
| Who calls X, and what do X's callees see, on both sides? | probes.toml `stack = N` + `callees = 1` (botfarm/repro expand it; `within` scopes the children), and on ours `--server "+rsf.trace F"` for #[hit]-only fns: one repro run + one replay (PROBES.md § Call chains, § Trace) |
| When did each join's EnterGame(s) and update frames run, ours vs vanilla, on one clock? | `replay joins <last-pid dir>` (§ Joins) |
| At which frame, in which stream, do two runs first part? | `replay firstdiv` (§ First divergence) |
| Where does a replay window first part from vanilla, in draws or a watched value? | `replay firstdiv <window dir> <replay out \| last-<pid>>` (§ First divergence) |
| A watched value's or static's whole series, or every frame it differs? | `replay statediff --watch … --series all\|diff [--static P \| --ent id --field P] [--max N]` (§ Watch) |
| Is this entity a replay-pinned puppet / tracked body in ours? | watch `fields=rsf.pinned` + `--series` (§ Watch) |
| Which saved field differs at the end of a window? | `replay statediff` (§ World-state diff) |
| Which saved fields differ between two runs of one regress entry? | `replay statediff --ab <last-A> <last-B>` (§ Diff engine) |
| What do probe.jsonl / trace.jsonl / watch.jsonl hold, floats decoded, for one fn/entity/field? | `replay probes <file\|dir> [--trace] [--fn S] [--ent N] [--field P] [--t a-b]` / `replay watch <file\|dir> [--ent N] [--field P] [--static P]` (PROBES.md § Reading records, § Watch) |
| Which entity did ours' traced fn act on, what did it return, at which pins' clock time? | `--server "+rsf.trace F"`: `Entity` params as net ids, `ent` = the first, `ret` always, `pt` (PROBES.md § Trace) |
| Line up ours' watch frames with vanilla's on vanilla's clock? | `statediff --watch --by vt` (ours' `vt` stamps; § Watch) |
| Re-arm vanilla probes without a restart? | `repro run --probes F` / RCON `rsf.probes F` (PROBES.md § Re-arming a running vanilla) |
| Does a connection get its server messages in another order or at another time (join rephase, an RPC to the wrong conn)? | `replay firstdiv` `wire` stream (§ First divergence) |
| Which messages did each side send after action N, when, and did one land just past its window? | `replay actions <report.json \| replay out> [--action N\|A-B] [--all] [--conn C]` (§ Actions) |
| Which entities does a `.sav` hold near a point (prefab, net id, pos, children)? | `replay sav near <file.sav> x z r [--prefab S]` (`sav.rs`) |
| A failed wave's entry: what did each pin's run do? | `tools/wave-attrib.sh` keeps `out/attrib/<stamp>/runs/<label>/<entry>/` (§ Wave attribution) |
| Is a result iteration-order dependent? | `regress run --canary` (§ Order canaries) |
| Is our port of a pure/native vanilla fn bit-exact, and on which inputs does it differ? | `data/oracle/<name>.toml` + `SERVER_DIR=<clone> task oracle:run`, then `task oracle` (TRUTH-EXTRACTOR.md § Oracle) |

## Output

Exit 0 when no life diverges (allow-listed differences aside), 1 otherwise, 2 on bad input. Per
life it writes `life<N>-ours.jsonl` (our server's `+rsf.capture`), `life<N>-server.log` (every
`rsf_server` line at debug, unix times) and `life<N>-pins.json` (the server's `+rsf.pins`).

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
  `decay.*` sets typed at vanilla's console (`tools/vanilla-console.ps1`) are in no client packet.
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
    respawning out of sight) are added as pins (`probe_spawns`). Pinned, not ported: each
    `entity.spawn` line takes the id vanilla's reply named for it (`spawn_ids`, `spawn_ids.rs`;
    `NetIds::take_next_as`, which passes over ours' own takes when it steps back), so whatever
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
  - `draws` (`draws.rs`, captures with `rand.jsonl`, docs/net/TAP.md): site → vanilla's
    `Random.State` `[s0, s1]` per call of a curated method in the life, same-site descendants
    dropped (a recursing `LootSpawn.SpawnIntoContainer` is one call). A refreshing container's
    `SpawnLoot` call and its descendants are tagged with the container (ClockTap's `loot` record
    just before it; `clock_ticks.draw_tags`): a tagged call opens only in ours' `SpawnLoot` of that
    container (`rand::with_scope`), so a container ours lacks (s22's unnetworked 30438) leaves its
    calls unused instead of handing them to the next one. Ported code draws through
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
    With vanilla's probes, a user no snapshot shows (a sleeper whose owner was away: hunt-15
    s23) gets its player's concluding `WoundingTick` (`CalculateRecoveryChance` at depth 1) when
    that is the player's first wound end in the window (`wounds::pin_probed`).
  - `npc_hits` (`npc_hits.rs`, several sessions): each `DirectionalDamage` on a replayed player
    whose `PointStart` is nearest an `assets/prefabs/npc/` or `assets/rust.ai/agents/npcplayer/`
    (scientists) entity or a monument sentry
    (`sentry_scientists/sentry.*`; scarecrows, turrets: AI the server does not run): time, user, type, the post-armor amount, a
    player-type NPC's `displayName (userID)` (`killer`: the death line names it); the server
    lands it as an unprotected, weaponless `OnAttacked` (`combat::npc_hits`; an NPC's melee
    `HitInfo` has no `WeaponPrefab`, so its lethal Slash kills outright, as vanilla's did), a
    Slash followed by `ServerUse_Strike`'s Flesh `ImpactEffect`. A hit an animal's `bites` pin
    also claims (both within range) lands once (`split_with_bites`): a Bite is the animal's,
    anything else the NPC's — it landed twice before (batch-2: bears beside the scarecrow).
    The wire misses hits by a shooter never networked to the target (hunt-13 s9, s32): with
    vanilla's probes, `probe_npc_hits.rs` adds each `BasePlayer.Hurt` whose `MarkHostileFor`
    names a player-type NPC the wire showed and no wire hit within 0.06 s stands for (its
    post-`ScaleDamage` total and majority type; no Explosion).
    An Explosion hit within 0.1 s of a pinned `npc_throws` grenade's boom by the same NPC is
    dropped: ours' replayed grenade lands its own blast (hunt-11 s15: players hit twice).
    The NPC itself is spawned and puppeted from the `npcs` pins below.
  - `npcs` (`npcs.rs`): each unsaved player-type NPC's snapshot, children, poses, state-changing
    snapshots and AI RPCs (`Signal.Attack` swings), replayed by `animal::puppet`; what hits it,
    its death and corpse are ours — docs/server/NPCS.md.
  - `npc_throws` (`npc_throws.rs`): grenades the NPCs' AI threw — vanilla's uid, first pose and
    group, flight and explosion time; the fuse draw, blast and damage are ours (docs/server/NPCS.md).
  - `npc_shots` (`probe_npc_shots.rs`, from vanilla's probes): each AI gunshot
    (`BaseProjectile.ServerUse`'s forced `CreateProjectileEffectClientside`) — gun, effect pose,
    seed, distance, the trace origin, the accepted hits (each `IsVisible(eyes, point, 300)`) and
    their damage scale; damage and effects are ours (docs/server/NPCS.md).
  - `fireballs` (`fire.rs`), `bodies` + `fixed_grid` + `game_lag` (`bodies.rs`): fireball
    rest/first `Think` and lifetime; the falls of explosives knocked loose after their first
    contact, vanilla's `FixedUpdate` phase per body and the game time its hitches lost —
    docs/server/COMBAT.md.
  - `inventory_ticks` (`ticks.rs`): when vanilla's `InventoryUpdate` invoke ran (its
    `note.craft_start`/`craft_done` and own `UpdatedItemContainer`s no client packet caused); the
    server's next run snaps to the recorded one within half a period (`entity::inventory`), as the
    invoke's period is `0.1 × Random.Range(0.99, 1.01)` per wake and server hitches shift it.
    `inventory_periods` (`_by_user`): per wake, its first run and the repeat its runs fit
    (`ticks::inventory_period`: ≥ 5 runs over ≥ 20 s within 25 ms of one grid, every other
    repeat twice as spread); the server runs on it (else 0.1). It decides the containers' saved
    `temperature` (the last run's hour): held-loot-s39 went from 26–27 ulps to exact. A capture
    with ClockTap's `inventory` record (every run's `tt`, per SteamID; tools/tap
    InventoryClockTap.cs) pins each run exactly instead (`ClockPins::inventory_run_after`).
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
    (`notify::missions`, docs/server/SERVER.md § Client console commands).
  - `hack_ticks` (`hack_ticks.rs`, several sessions): per crate uid, each `UpdateHackProgress`
    broadcast of vanilla's 1 s `HackProgress` invoke; the server snaps its own grid to the nearest
    (`loot::hackable`; only runs a client saw are on the wire).
  - `contacts_phase` (`missions.rs`, several sessions): the first
    `CLIENT_RecieveLocalRelationships` on the pins' clock — vanilla's 5 s `SendRelationships`
    phase (docs/server/SERVER.md § Contacts).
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
  2026-10-30: batch-3 3089 actions with replies, 44 differ (43 `inventory.giveid` "inventory
  full?" — inventory state, 1 `craft.fasttracktask`); batch-2 1761/77 (`app.regeneratetoken`,
  `global.version`, `global.status_sv`, `app.pair`, `cui.endtest` unported); batch-1 162/8.
  Following parented spawns to their root (above) took batch-3 6706 → 6582 on master fece213:
  far children (other players' held items, vehicle seats/storage, crate markers, code locks)
  that one or both sides had counted as near; it moves other branches' baselines.

## Several sessions, marker windows (botfarm)

```
cargo run -p replay -- <tap.jsonl> --fast --session all|<conn,#N,…> [--from-mark L] [--to-mark L]
    [--save <window's .sav>] [--server "+moderatorid <id> …"] [--server-log F] [--out DIR]
```
`--session all` (or a list), or any marker flag, replays every selected connection into ONE
lockstep sim (`multi.rs`, `multi_drive.rs`; lockstep only), each as its own connection
(ours: 1, 2, … in the order of their first FinishLoading), and writes `report.txt`,
`report.json`, `ours.jsonl`, `server.log`, `pins.json`. The single-session path above is
unchanged (the gate's).

- **Members** (`group.rs`): each session's cut of the window — from its first FinishLoading in
  it (or the window's start, for one in game then: *preconnected*) to its last packet or the
  window's end. A session that ends earlier sends its disconnect at vanilla's time, so the others
  see it become a sleeper.
- **One clock.** The lead (first FinishLoading) joins at 0 and its FinishLoading is the origin;
  later joiners connect so their Ready lands at vanilla's offset from the lead's (from the start
  of the frame that handled it, `plan::ready_frame`, plus the 1 ms packet delay: the life story
  counts from that frame), and every life
  packet goes out at `origin + (vanilla t − vanilla origin)`, never before its own FinishLoading.
  For a window the origin is the moment every preconnected member has rejoined (their join
  packets back to back): the server's pins clock is held until then (`hold_clock`,
  `populate::pinned::start_clock`) and the members vanilla had awake are woken (`end_sleeping`).
- **One step per vanilla frame.** Vanilla drains every queued message at the start of a frame
  (`ServerMgr.Update` → `Net.sv.Cycle` → `ProcessRead`) and handles them all at that frame's
  `Time.time`. Captures since fix-frames stamp each client packet with its frame (`f`, `tt`;
  docs/net/TAP.md); `rsf_net::tap::group_frames` gives every packet of a frame the first one's
  time (`Pkt::frame_t`: the frame's own `tt` on the warped clock, `Warp::frame_start` — the
  wall-clock warp put a long frame's packets up to 24 ms off it, a frame before or after
  `clocks::frames`' life-story frames), so `client::queue` makes them due together and they
  reach one sim step, members tied on a due time in vanilla's arrival order. A junk tick and its
  correction 0.1 ms later then cancel in one `FinalizeTick`, as vanilla's (social2-poi-s38's
  x=1e30 tick: 192 → 125 differ). Older captures take their frames from ClockTap's records
  (`frames.rs`; `--frames false` turns it off): vanilla reads a frame's packets before it writes
  any record of that frame, so a packet's frame is the first recorded frame after it (every
  packet of 10 stamped windows agreed). Only where the records before and after the packet are
  of adjacent frames (`Time.time`s under two of the capture's shortest frames apart): turret-only
  stretches skip ~20 frames, and lumping their packets answered a join's gives in one frame
  where vanilla took several. A derived frame starts at its first packet's warped time, not its
  `Time.time`: the frame after a hitch keeps a `Time.time` one step on (the next catches up), up
  to 60 ms behind the warp every pin and probe is on (hang-spread-s29's shots ran that early).
  Captures without records keep per-packet times: a fixed sub-ms gap is not vanilla's frame
  boundary (`git log --grep coalesc`). Ours stamps one frame's responses alike, so probes'
  user-less records (`probes::slot_of`) break a tie between members' windows by vanilla's later
  action, as vanilla's side does.
- **Window from a save** (`marks.rs`): `--from-mark` opens at the first marker with that label
  (`rsf_net::tap::parse_line` → `Line::Mark`), `--to-mark` closes at the first one after.
  `--save` is the `.sav` the orchestrator copied right before the start marker: preconnected
  players come back from it as sleepers (`SpawnPlayerSleeping`), and the runtime-world pins only
  add what the save lacks. A preconnected player missing from the save is flagged in the report
  (it joins as a new one). Such a save is a running server's state, so the pins carry
  `live_save`: held entities keep their saved holster/hand visibility instead of vanilla's
  `PostServerLoad` hiding them (vanilla never reloaded), and sleepers' modifiers count as sent,
  except for the users in `modifiers_unsent_users` (`modifier_sends.rs`: vanilla sent
  `UpdateModifiers` within 1 s of their first FinishLoading, i.e. it booted since they last
  played). A botfarm segment (`--segment`,
  docs/net/BOTFARM-RUN.md § Segments) is the same shape mid-window: `--from-mark seg-<n>-<k>
  --to-mark segend-<n>-<k+1> --save seg-<k>.sav --save-end seg-<k+1>.sav --save-mark
  segend-<n>-<k+1>`; the pins (draws included) are cut to the window, so no trimming is needed.
- **Pins** (`multi_pins.rs`): what vanilla rolled for everyone — world, gone, spots, launches,
  fireballs, lookups, despawns, impacts, merges, bodies, fixed grid, animal tracks and the `draws` — is
  read once off the whole capture (`session::global`: every line, each send once) on the pins'
  clock. Per member, moved onto it and merged in vanilla's order: gives, consumes, the bites it
  took (`userid`), its InventoryUpdate runs (`inventory_ticks_by_user`) and each `RespawnAt`
  (`spawns`, per userid, in place of `rsf.spawnpoint`; a rejoin into a sleeper or a dead life has
  none) and each fresh join's created point (`new_players`: its first own snapshot after the Ready
  when dead, `plan::new_player_point`; RespawnAt's `SetParent(null)` re-groups there before the
  spawn). What the window's save cannot carry (`saved.rs`): `previous_lives`, the users whose first
  member in the window has a dead life (later dead rejoins follow our own deaths; vanilla's `UserPersistence` had their last life story: their new player waits dead,
  rsf_server::combat::persistence) with `previous_life_stories`, that story as the member's first
  `OnRespawnInformation` showed it (proto hex), and `saved_despawns`, each saved `generic_world`,
  `player_corpse`, `item_drop_backpack` or `item_drop` vanilla destroyed in the window with no
  client RPC on it (its despawn timer, armed before the save and not in it, ran out): the server
  re-arms its `IdleDestroy` / removal for that time when the pins' clock starts; and
  `window_closes`, a saved construction seen losing its demolish (0x100) or rotate (0x80) flag
  (the unsaved 600 s `Invoke`): the server, which keeps a live save's open windows, closes it
  then (`building::block::arm_window_closes`); unseen ones stay open.
- **Per-connection diff.** Each member is diffed with `align::life_report` against vanilla's
  replies to that connection: its own lines plus multi-recipient lines listing it (`conns`,
  docs/design/BOTFARM.md); a capture without recipient lists attributes every such line in the
  member's time span to it (`Shared::All`). Other players map by userid (`remap.rs`), so actions
  on another bot and what it sees of them (`(other)` keys) compare. `--server-log` gives are
  matched per member.
- **report.json**: `{mode:"multi", window{start,end,from_mark,to_mark,origin,ours_origin},
  totals{connections,actions,differ,unmapped,kicked}, connections:[{conn,userid,start,ours_conn,
  preconnected,first_divergence,first_cause,report}], causes:[{kind,target,reason,count,actions}]}`.
  `report` is the life report above (per-action `vanilla`/`ours`/`missing`/`extra`/`log`, now
  with the target's vanilla id). `start` = the session's unix start: an action happened at
  `start + report.window[0] + vanilla_t` on the tap clock. A cause (`causes.rs`) groups differing actions by `<action>
  missing|extra <first key's message kind>`, the target's prefab (`player` for players) and our
  first `rsf_server::validate` line in the window, digits masked; most frequent first.

Checked 2026-10-28: the M5 capture's two sessions (same user: a 24 s session, then the 737 s one
waking its sleeper) in one sim with `--server-log`: 0/5 and 2/509 differ, 0 corrections (single
session: 0/509; the two left are a lock's `update` and a belt `UpdatedItemContainer` one
InventoryUpdate apart). Synthetic markers in a copy of the M5-2 capture: a window from before the
join to mid-session, 0/7; one opening with the player in game (default save, so it rejoins as a
new player: the flag above), the rejoin, wake and clock hold run, 5/13 differ on its missing
inventory. No capture yet has two players in game at once; the botfarm's are the first.

## Frame grid (`+rsf.framegrid 1`, `clocks/grid.rs`; opt-in)

Ours' free clock steps 240 fps from the *previous* step plus every packet, pin and timer
deadline, so adding or dropping one step re-phases every later frame (fix-ai9: dropping pin
deadlines moved 48 entries). With the grid, once a window opens and while the capture's
SaveClockTap frame records last (`clock_ticks.frames`/`frame_runs`: 63 of 167 entries, those
with `save_rt`; the rest keep the free clock), the sim steps only on vanilla's frames
(`open + Time.time − frame_origin + frame_lag`, the packets' clock) at vanilla's `deltaTime`:
- packets arrive on their frame (± `REACH` 0.5 ms; stamped and derived frames line up);
  ours' timers, fixed-rate schedules and weapon events run in the first frame after they fall due;
- pinned terrain checks (`clocks::terrain_check_due`) run on their ClockTap record's frame (`tt`,
  `terrain_frames`): a wall stamp at a frame's start fell on either side of its step (gf41);
- pinned animal events (`puppet::frame`) run in the frame their stamp falls in
  (`grid::due_in_frame`), as do member disconnects (their stamp is vanilla's last send, inside
  the frame that dropped them: `multi_drive` snaps them back to it);
- a joining member's handshake replies (ours' client, not vanilla's) step on arrival, else each
  round trip waits a frame (0.125 s at the save hitch); a split frame takes `now − prev` as dt;
- the end save keeps its exact step, on vanilla's save frame + `frame_lag` (§ Clocks, end gap).
Why it is the goal: the free clock's frames are packet-driven, so frame-count rules land on ours'
4.17 ms frames, not vanilla's (deaths-npchits-s14: `NetworkPositionTick`'s six-send tail after a
mortar stops, 22 ms vs vanilla's 37 ms, decides a group invoke's reschedule; grid 51 → 32 differ).
Without the opt-in the recorded frames still hold the hurt triggers' 1 Hz ticks
(`vehicle::hurt::ticks`) off a free step strictly between two vanilla frames at most one free
step apart (`grid::between_frames`): vanilla ran that invoke in the later frame, after its
packets (deaths4-sleeperwound-s23: the kick at 388.3116 before the hurt due 388.3115). Moving
whole free steps onto the packet's frame instead was tried (gatherfarm29): it reordered sends
from the first second in inv5-beartrap-s31 (66→132 differ) and deaths-woundroll-s15's ballista
dts (27→345 probes≠). Hitch frames are left alone: ours' timers landing just after one's start
would move a whole hitch late (frames-siege-r2's respawn update: 37 ms).
Each frame's `realtimeSinceStartup` and the subscription passes' reads are recorded too, not
pinned yet (TAP.md § clocks, `frames` `rt`/`drts` and `subs`).
Regress: `frame_grid = true` under `[replay]`, or `RSF_REGRESS_FRAME_GRID=1` for a trial on all.
Status (gf39, 185 entries, 83 with frame records): 51 better or equal, so opted in; 32 grid
fails (all pass free), by cause in research/gatherfarm-handover.md § fix-gatherfarm37, § fix-gatherfarm39.
A bot's leave lands on the frame that read its DisconnectReason (`group::Member::leave_frame`).
Default once the worse causes are fixed.

## Regression set (`task regress`, `regress/`)

```
task regress:pin -- <run-dir> <name> [--map F] [--colliders F] [--note T] [--from-mark L --to-mark L]
task regress -- [name…] [--update | --accept REASON] [-j N] [--keep N]   # = replay regress run; -j 4 default
```
Captured windows (a botfarm scenario dir or `repro` `r<n>`) that must not get worse.
`pin` copies tap.jsonl, window.sav, rand.jsonl, probe.jsonl and the world's `.map` (default
`<run-dir>/../vanilla*/*.map`) into `out/regress/<name>/` (reflinks on btrfs), replays it once
and writes `data/regress/<name>.toml`: the replay flags botfarm used (marks `start-<n>`/`end-<n>`,
the members as moderators), a blake3 per file, and `[expect]` = today's numbers. `run` replays
every entry in parallel (output `out/regress/<name>/last-<worktree>-<pid>/`, log `.log` beside it, per checkout and process since `out/` is shared; the verdict line
ends with it; "the newest run" is always your checkout's: `out/regress/<name>/mine` in firstdiv/statediff/randdiff/joins paths, `firstdiv|statediff out/regress/<name>`,
`replay regress mine <name>`, none of yours = an error; older `last-<pid>` dirs work passed explicitly; each run ends by pruning every
entry to its newest 3 runs plus those of live pids: `--keep N`, `RSF_REGRESS_KEEP`, or
`regress prune [--keep N]` alone) and prints one line
each: `PASS`, `FAIL` (a ceiling exceeded, or an `absent` cause back), `MISSING` (a pinned file
gone or changed: re-pin, never skipped), `ERROR`; exit 0 only when all pass. Ratchet: `max_differ`,
`max_unmapped`, `max_kicked`, `max_unequal_probes` only go down (`--update` lowers them to the
current numbers); `causes` is the list at the last pin/update, and a cause gone by the next
`--update` (or gone between the capture's own replay and the pin) joins `absent`, matched as a
substring of `<kind> @ <target>: <reason>`. Loosening is `--accept "<reason>" <name…>` (names
required): ceilings reset to the current numbers, causes back leave `absent`, and the reason plus
what it let through is appended to `[expect] accepted` (re-saves drop TOML comments). Use it only
for a reviewed trade, e.g. a fix that pairs more actions and so exposes other areas' causes.
`kicked` counts only ours' kicks vanilla's window did not have: each kicked connection pairs with
an unused in-window kick in the window's `vanilla.log` of the same user and reason (`regress/kicks.rs`);
paired ones show as `(+N as vanilla)`. The log is pinned with new entries, copied into older
entries' stores from `source` on their next run; without one every kick counts.
Seeded with the siege windows of 2026-11-03: repro r1/r3/r6/r11/r12 (mortar), r2/r5/r10
(ballista), r7 (console-spawned guns), siege-wire s1–s4 (6 bots, 50–90 s each; the set takes
~2 min at -j 4, ~1 GB per replay). An entry with a pinned `window.end.sav` replays with
`--save-end` (§ World-state diff). `live_animals = true` under `[replay]` (trial on all:
`RSF_REGRESS_LIVE_ANIMALS=1`) runs ours' animal AI instead of their pins (docs/server/AI.md § Server).
Only captures whose `rand.jsonl` has `gen2_state` records (tap since fix-ai5) should carry it:
elsewhere ours' brains start fresh and an AI fix can only move them away from vanilla's unrecorded
animals. `run` marks such an entry `WARN` and refuses `--accept` on it (`entry::check_live`); drop
the flag instead; `regress pin … --live` sets it and refuses such a capture. No entry runs live
without the records since fix-ai9.
`RSF_REGRESS_SERVER='+rsf.trace F'` adds server args to every entry's replay (a trace on a
filtered run; part of the cache key like every `RSF_*` var).
`RSF_REGRESS_TRUTH=<dir>` replays every entry on a staged truth dump (a truth run's impact before
it replaces out/truth).

### Outcome cache (`regress/cache.rs`)

A `--fast` window replay is deterministic, so `run` stores each entry's numbers in
`out/regress/<name>/cache/<key>.json` (newest 6 kept) and reuses them: the key hashes the replay
binary's bytes, the entry's `[replay]` section and pinned checksums, the bakes it reads
(`out/{truth,physics,building,combat,climate,occlusion,ledger}`, by path + size + mtime), every
`data/` file outside `data/regress/`, `STATEDIFF_EXAMPLES` and every `RSF_*` env var set
(trial switches such as `RSF_LIVE_CRITTERS` included; not `RSF_REGRESS_KEEP`/`RSF_COVERAGE`). Ceilings are judged fresh on every run (`--update`, `--accept` included),
pinned files are still verified, and a reused line ends `[…s cached]` with no `last-<pid>/` output.
`--fresh` replays anyway (the output dir for a FAIL you want to read). `--cached-only` replays
nothing: exit 3 when any entry misses, else the normal verdict; `tools/fixgate.sh` tries it before
taking the gate lock, so a re-gate on an unchanged binary (an accept, a pin, a docs commit) needs
no gate lock and replays only new entries.
The key trusts the binary, not the commit: a binary built from the wrong tree (a shared build
worktree moved mid-build) hits that tree's outcomes under any label. Builders that cache binaries
per commit (`replay-at.sh`, `wave-attrib.sh`) hold a lock over checkout + build + copy.

### Quick tier (`regress run --quick <area>`)

Runs the entries of one area plus every `rng_canary = true` entry (the ones a shared-RNG draw
shift moved before: research/iteration-speed.md § 4). An entry's area is its `area` field, else
its name up to the first `-` without trailing digits (`combat2-eats-s18` → `combat`); the
ballista/mortar repros say `area = "siege"`; `regress pin … --area A` sets it. The inner loop of
a fix agent; the full set still runs before push and once per wave.

### Merging (`tools/merge-regress.py`, `tools/merge-wave.sh`)

`.gitattributes` sends `data/regress/*.toml` through a merge driver, so these files never stop a
merge. One-time per clone (worktrees share it):
`git config merge.regress.driver 'python3 -I tools/merge-regress.py %O %A %B'`. It keeps ours'
values, adds keys only theirs has, takes the lower of each `max_*` (unless a side raised it above
the merge base with a new `accepted` reason: that raise stays) and the union of `accepted` and
`absent`. The result may be tighter than the merged code meets; the wave script re-measures:

```
tools/merge-wave.sh [--push master] [--test] [-j 2] <branch>…   # from the receiving checkout
```
It merges each branch (origin/<branch> if pushed; a code conflict skips that branch), builds once
(build lock), `regress run --update` once (gate lock), then for failing entries applies the
branches' commit trailers `Regress-Accept: <entry>: <reason>` as `--accept "<reason> [<branch>]"`.
All pass: it commits the ratchet (and pushes with `--push`). Else `out/merge-wave/<stamp>/attribution.md`
lists, per failing entry, each branch's committed ceilings and the failing entries replayed with
each branch worktree's own `target/sim/replay` (and the base's `out/bin/<base>/replay`), so the
branch whose numbers moved is named without a rebuild.

### Selective gate (`tools/porttags`, `#[hit]`)

Every non-const `/// port:` fn of rsf-server carries `#[crate::probe::hit]` (or `#[port]`, which
sets the same bit): a static flag set on its first call, listed at exit by
`rsf_server::probe::write_hits` when `RSF_COVERAGE=<file>` is set. `regress run` sets it per
replay and keeps the newest plain (non-canary) replay's list as `out/regress/<name>/coverage.json`.
`porttags lint` (a fixgate stage) fails on a port fn without the attribute; `lint --fix` adds it.
It also fails a `/// port:` line naming several methods (SERVER.md § Port ledger convention) and any
`cfg(test)` under `crates/rsf-server/src` (SERVER.md § Tests).

`porttags select [--base origin/master] [--head REV] [-v]` maps the diff merge-base..head (the
working tree plus untracked files without `--head`) to entries:
- a changed line inside a port fn → that tag (a nested helper counts as its fn);
- inside another fn, or a struct/enum/field/const → the port fns a name-level call graph of
  rsf-server reaches (`porttags/src/graph.rs`): fns naming it, climbing through non-port ones up
  to 4 levels, plus the port fns each non-port fn on the way calls directly (a system with no
  port caller runs whenever its port callees do). `module::name` paths resolve exactly; a bare
  name only when few fns define/name it, else within its file. Reaching nothing → ALL;
- another item-level line → the file's tags (none → ALL); `use`/`mod x;` lines, blank and
  comment lines, `#[cfg(test)]` items and `tests.rs`/`*_tests.rs`/`tests/` files → nothing;
- `crates/rsf-io/src/device/` (`porttags/src/io.rs`): rsf-io's `traced` names are coverage tags
  too (`rsf_io::cover`, on under `RSF_COVERAGE`; `coverage.json` `io_instrumented`). A line in a
  fn → its `traced` literals; one in a fn without any, or outside fns → every device file's;
  `mod.rs`/`virt.rs` (kind map, dispatch) → ALL. An entry whose coverage predates the io tags is
  picked ("no rsf-io coverage");
- other crates' `src/main.rs`, `src/bin/`, `examples/`, `benches/` (not linked into the replay) and
  `select::UNREACHED` (linked, never run by a replay: rsf-client's bot driver) → nothing;
- **ALL** for any other workspace crate the replay binary links (`cargo metadata`: tools/replay,
  capdiff, rsf-net, rsf-physics, rsf-antihack, rsf-port, …), `data/` outside `data/regress/`,
  `Cargo.lock`, `Cargo.toml`, `rust-toolchain.toml`;
- selected: entries whose coverage holds a changed tag, plus every `rng_canary` entry, every
  entry whose toml changed and every entry without coverage yet. Prints `ALL` or the names.

`tools/fixgate.sh` runs only those (its `select` line names the count); `FULL=1` runs all, and only
a full green gate is stamped. `tools/merge-verify.sh` (`FULL=1`) and `tools/merge-wave.sh` always
run the full set on master, which catches what the name graph misses (trait dispatch, closures
stored and called elsewhere, a bare common name used outside its file).

**VECTORS** (port harness, research/port-harness-design.md § 6.1): fixgate's test stage sets
`RSF_VECTORS_STATUS`, so `crates/rsf-server/tests/vectors.rs` writes per-fn pass/fail/skip
counts to `out/gate/<run>/vectors.json`, and `select --vectors <it>` prints `VECTORS` when the
diff maps to tags only (no entry toml changed, not ALL) and each passes ≥ 2 vectors
(`porttags/src/vectors.rs` `MIN_PASS`) with no fail (a known.txt fail counts) or skip. Fixgate
then skips regress. A change outside port fns, to a fn without vectors or with a failing one
selects as above. `FULL=1` (merges) ignores it.

**Vector-Skip** (§ 6.2): `porttags lint` also fails a port tag new since merge-base(`--base`,
HEAD) that `out/census/*.json` shows vanilla calling and that has no
`data/vectors/server/**/<T.M>.jsonl`. Capture vectors (PROBES.md § Vectors), or put
`Vector-Skip: <T.M>: <why>` (reason required) in a commit message since the merge-base. Without a
census the check is skipped with a note.

**Perf-only changes**: the bar is byte-identical run dirs, not regress PASS. An order change inside a
frame (sends, draws) passed 184/184 once and only a byte compare caught it (fix-simbrain1). Copy the
base and the branch replay binaries out of `target/`, then
`tools/ab-bytes.sh <base-replay> <branch-replay> <entry>…` on the entries the change touches plus
one other. It prints `same|DIFF` per `.jsonl`/`.sav`/`.json` output and `statediff --ab`, and exits
1 on any DIFF. A moved call site can change a `site` line number in `det-spawns.jsonl`: check
that diff by hand. Master binaries: `out/bin/<sha>/replay`. A DIFF counts only if the base
binary run against itself (`ab-bytes.sh <base> <base> <entry>`) is identical: ai9-bears
(2026-11-20) differs run to run in ours/aitrace/randlog with equal state, so it is no byte-compare entry.
The script takes the gate once for the whole compare, at merge priority (`LOCK_PRIO=1`) for up to
`AB_PRIO_MAX` (12) entries: a compare holds it a few minutes and gates a merge. Per-run holds yielded
to every merge: on 2026-11-21 five perf branches waited ~8 h each for ~15 s of runs per hold
(`out/.locks.log`). Merge `origin/master` before the first compare and compare against
`out/bin/<merged base>/replay`; a merge after a clean compare means compiling and comparing again.

### Port progress (`porttags progress`, `task port:progress`)

The porting metric: how many of the methods vanilla calls (`out/census/<build>.json`) carry a
`/// port:` tag on master, per `--step` hours (default 24) since `--since` (default 14 days), also
weighted by call count, with the newly tagged count per step. `--merges` adds each first-parent
merge's new tags and how many of them vanilla calls, then the share of merges that tagged none.
It ends with untagged called methods per census system. Regress fixes, pins and timing work don't
move it; a tag sweep over existing code does (`porttags1`, 2026-11-20), so read jumps against
`+lines`. Methods new since the census build don't count until `rsre census` reruns.

### Pins ratchet (`porttags pins`, `data/pins.toml`)

Each `rsf.pins` section the server reads (`porttags/src/pin_sections.rs`: the keys of
`gather::pins::Full`, through `#[serde(flatten)]`; a `…Pins` field's keys as `field.key`, e.g.
`clock_ticks.turret`) has one entry in `data/pins.toml`: `[pins]` with the vanilla `Type.Method`s
it stands in for (globs as in data/systems.toml; `rsre packet`/`census` mark them "pinned"), or
`[none]` with why it replaces no method (replay plumbing, engine timing, pre-window state). Their
union is the pinned-method count. `porttags pins [--base origin/master]` (a fixgate stage, so also
merge-wave's `--test` gate) fails when a method is pinned in the working tree but not at the merge
base without a commit trailer `Pin-Add: <Type.Method>: <why it can't be seeded>` in merge-base..HEAD
(a swap counts as an add; moving a method between sections does not), and when a section is
read but unmapped or mapped but no longer read. Removed methods are listed as progress. Seeding
(`draws`, the per-site streams) is the alternative a trailer argues against.

### Bisect (`tools/regress-bisect.sh`)

```
tools/regress-bisect.sh <entry> <good-sha> <bad-sha>
```
Walks the first-parent chain good..bad, groups commits that leave the binary's inputs (`crates`,
`tools/replay`, `tools/capdiff`, `Cargo.*`) alone into one step, and bisects the steps with the
archived binaries `out/bin/<sha>/replay` (merge-verify and `merge-wave --push` archive each pushed
master binary; `botfarm archive` keeps the newest 15). Only when no archived binary is left in the
range does it build the middle step (build lock, worktree `../rf-bisect`) and archive it. One
replay at a time, so no gate lock. Every binary is judged by this checkout's `data/regress/<entry>.toml` (outcomes cached per binary); an
ERROR (an old binary on a newer bake or toml) skips that step. Output: `FIRST BAD <sha> <subject>`
and the entry's `report.txt` diff, last good vs first bad (`DIFF_LINES`, 80).

### Wave attribution (`tools/wave-attrib.sh`)

```
tools/wave-attrib.sh out/merge-wave/<stamp> [--merged SHA] [--entries "a b"] [--no-bisect]
```
For a failed merge wave: the merged sha is build.txt's `gate <sha>` (else `--merged`), the base
and pin shas come from its first-parent merges named by the wave's `merge-*.txt`, the entries are
regress.txt's FAIL/ERROR/MISSING less trailer-accepted ones. It builds base, merged and base + each
pin (fixed-date merges in worktree `../rf-attrib`, `git reset -q --hard` before every checkout;
build lock, `nice -n 10`, `-j 4`, one at a time) and caches binaries by their inputs' tree ids
(BIN_PATHS above) in `out/attrib/bin/<key>/replay` (`out/bin/<sha>` is used when there). Runs
serialize on `out/attrib/.wave-attrib.lock` (both worktrees are shared), and a build whose worktree
is no longer clean at its sha afterwards is not cached (batch 38's merged binary was built from a
concurrent run's tree, so merged and npc49 read as flakes). Every
binary runs the entries with `regress run -j 2` (no gate lock, no `--update`) in worktree
`../rf-attrib-judge` at the merged tree, so all are judged by the failing tree's tomls; an entry
that timed out is re-run once alone. A pin moves an entry when its numbers differ from base's.
A pin that alone moves some entries is bisected over its first-parent commits (base..pin, steps
grouped like regress-bisect, each built as base + the step's first commit, or, when that merge
conflicts (a pin whose later commit merged master), as base + the pin's tip with its own later
non-merge commits reverted (`revert_onto_base`; gf24's batch 27: 22 of 25 steps testable, 2
by merge alone); bad = any of those
entries FAILs; numbers off base's are no test: earlier commits move entries the other way). Output: `<wave>/attribution-auto.md` (table of the fields that
differ from base, verdict per entry, bisect steps), runs and logs in `out/attrib/<stamp>/`; each
entry's replay run dir (report, watch, draw logs) for base, merged and every pin in
`out/attrib/<stamp>/runs/<label>/<entry>/` (~50 MB each, `RUNS=0` keeps none; bisect steps' aren't
kept; a label whose binary another label already ran has a cached outcome and no run dir), ready for `replay firstdiv`/`statediff --ab` between labels.
Background it: a 3-pin wave with a bisect is ~1 h when nothing is cached.

## Checkpoints (`regress checkpoint`, `tools/retry.sh`)

```
botfarm repro run <script> --segment 10            # vanilla saves seg-<k>.sav every 10 s in the window
replay regress pin out/botfarm/<run>/r<n> <entry>  # keeps segments.json + every seg-<k>.sav
replay regress checkpoint <entry> (--before <secs | #action> [--user U] | --at-firstdiv) [--span S]
replay regress compare <entry>@<k>                 # its newest run vs the parent's over the same span
tools/retry.sh <entry>@<k> [--watch SPEC] [--no-build]
```
A fix loop replays only the part after the divergence. `checkpoint` (`regress/checkpoint.rs`)
picks the last vanilla checkpoint at least 1 s before the target. The target is seconds after the
window's start, action `#N` of the parent's newest run, or `--at-firstdiv`: the earliest of that
run's first differing action/ForcePosition and its first in-window pinned-draw mismatch
(firstdiv's draws stream). It writes the derived entry `<entry>@<k>` (`@<k>-<j>` with `--span`,
which ends at the first boundary `S` s on, with `--save-end seg-<j>.sav`). The entry opens at
`seg-<n>-<k>` from `seg-<k>.sav` and its store holds reflinks of the parent's files. Its toml is
`out/regress/<entry>@<k>/entry.toml`, outside the gate set until copied into `data/regress/`. Its
ceilings come from its first run, which `checkpoint` prints beside the parent's same span:
`part-only` = actions differing only (or differently) in the part, and how many fall in its first
second. Run it like any entry. `tools/retry.sh` does an incremental locked build of `replay`
(ours runs in-process), `regress run --fresh`, then prints the verdict, `firstdiv` against
vanilla, and `statediff --ab` against the previous retry. Runs are kept as `retry-<worktree>`/`retry-prev-<worktree>`
in the entry's store, outside the prune.

Re-sync (a window opening mid-game, the same path as botfarm's segments, BOTFARM-RUN.md
§ Segments):
- `populate::rejoin`: a preconnected player rejoins while the pins' clock is held. Its
  EnterGame team update and its first re-hold's deploy cooldown are skipped, because vanilla's
  never left.
- `gather::standing` (pins `standing`, tools/replay `standing.rs`): vanilla saves no ore
  hotspots or tree markers. Those alive at the window's start come back with their uids and are
  linked to their nodes, together with the ore streak, the tree's level, last hit, pending
  `StopBonusGame` and bird cycle, read off the client's stream before the window.

Measured 2026-11-19 on `ckpt-gather-r1` (repro gather + mutate, 102 s, 10 checkpoints, whole
replay 0/115 differ). Part-only actions over @1..@10 went from 26 (6 in the first second) to 8
(0). Left: @4, 2 ore-hotspot hits (a spot replaced around the boundary), and @9, 6 actions where
ours' AntiHack rejects the rejoined client's first ticks (`too_far`, see below). On
`ckpt-hunt-r2` @2: 5 part-only, all projectile hits on a boar in its first 3 s. The cause is
not measured yet: a projectile fired before the boundary, or the pinned animal.
A part's end-state diff is smaller than the whole's (49–12 vs 55): differences made before its
checkpoint are re-synced away. Compare entities with `statediff --ab` of both runs, not counts.
Timing (replay only, `--fast`): gather whole 12–16 s vs @7 5 s, @9 3 s; hunt whole 10 s vs @2
8 s. About 5 s of each run is boot and save load. The locked build waits behind
the build queue: a retry measured 790 s with a merge queued, almost all of it waiting.
Not re-synced yet: projectiles fired before the checkpoint (`firedProjectiles`), AntiHack state
(the tick path end and its pauses), pending invokes other than `StopBonusGame`, live animal
brains (pinned animals re-sync), and clans changed inside the window (the clans db is the
window start's). `firstdiv`'s wire stream sets ours' rejoin against vanilla's in-game traffic at
f0: read past it.

## Draw log (`+rsf.randlog`, `replay randdiff`)

Every `rand::` draw of ours goes to `+rsf.randlog <path>` in rand.jsonl's shape plus `gen`
(`pin`/`sim`/`cursor`), `n`, `call`, `frame`, `at` (caller file:line) and, with
`+rsf.randstack N`, `stack`/`sys` (record format: `crates/rsf-server/src/rand/log.rs`). `regress
run` always writes `last-<pid>/randlog.jsonl` (~1 MB per window).

```
replay randdiff <ours A randlog | dir> <ours B randlog | dir>        # a change vs its baseline
replay randdiff <vanilla rand.jsonl | dir> <ours replay out dir>       # port gaps vs vanilla
```
- **A/B** names the first record where the runs part and, separately, the first unpinned draw
  that differs, with per site how many of B's later unpinned draws start from a state A never
  had. Each site has its own stream, so only sites whose own draws changed should be listed.
  Places compare by site, generator and `at`'s file (a one-line source shift is the same place).
  Use it first when regress entries move after a change: run the entries with the baseline
  binary and the new one, then randdiff the two `last-<pid>` dirs.
- **vs vanilla** uses the replay's `pins.json` `draws` (exactly the calls ours had) and reports per
  recorded site the first call ours never opened (`Missing`), drew less of (`Incomplete`), drew
  > `--tol` (0.25 s) off vanilla's time (`Moved`, after the median offset), or ran past (`Extra`);
  plus the unrecorded sites ours draws only unpinned (port gaps where vanilla's draws aren't ours).
- `DoTick/<Type.Method>` sites: InvokeRandomized's ±random jitter of an IOEntity's repeat
  (tools/tap `JitterTap.cs`, AutoTurret left out: ~450 records/s at monuments), tagged by net id;
  ours replays them from `rand::jitter` (IO graph invokes and `entity::invoke_handler`).

## Spawn stream (`det-spawns.jsonl`, `replay spawndiff`)

Every net id taken, entity spawned and entity killed, beside the randlog: vanilla's from tools/tap
(`RSF_DET_SPAWNS=<last frame>` with determinism-run.sh; `f` = frame, -1 = boot, `what` =
entity / `item:<shortname>` / container, `site` = managed callers; `tools/tap/src/SpawnLog.cs`),
ours' from `+rsf.randlog` (`frame` = sim frame, 0 = boot, `site` = the `NetIds::take` caller;
`determinism/spawnlog.rs`).

```
replay spawndiff <vanilla det-spawns | dir> <ours | dir> [--offset 1] [--frames N] [--json F]
```
Aligns the two id streams (boot and live separately: `+rsf.detids` restarts ours at vanilla's
start uid) by label and names the first missing / extra / out-of-order take, the first after
boot with the next few, where ours' id drift changes, missing/extra counts per label, save
records only one side spawned and kills differing per frame and prefab. Vanilla's boot
map-entity order is normalized by the tap (`SpawnOrder`, sorted by prefab@position); ours spawns
truth `mapentities.json` in that order (`entity/map_entities.rs`; one world's, tagged
`seed`/`size`: the installed dump is det's 1000/12345, so the 2000/2026 regress windows get none); they are never saved
(`DisableSave`), and a window's live save spawns them with ids aside (vanilla made them at its
own boot). Boot also covers modular cars' chassis/`GiveUIDs`/module items
(`vehicle/modular_load.rs`); deep-sea boats' `LootFill` needs truth `lootfill.json`
(`loot/fill.rs`).

**Parent and position** (`spawndiff/lineage.rs`): paired entity takes compare their parent at the
end of the spawn frame (vanilla's parent id through the pairing's id map) and, for roots on both
sides, their position beyond `--pos-tol` (0.01 m; bit-unequal ones within it are counted with max
ulps). Kinds: `unparented in ours`, `parented only in ours`, `other parent` (also what a
same-label spawn order swap looks like), then later reparents. Both logs write
`{"ev":"parent","f"|"frame","id","parent"}` per SetParent of a spawned entity (tap `SetParent`
postfix; ours `spawnlog::parented` from `children::parenting`, `parent::set_parent`,
`farming::parent`). Vanilla's `SetParent` after `Spawn` (NPCSpawner/JunkPileWaterSpawner
`attachToParent`) shows only through these events: on a capture before them (2026-11-18), ours-only
parents are listed as unconfirmed and don't fail the run. Ours reads position at the end of the
frame, vanilla at `Spawn`: NPCs that settle in their spawn frame differ by design.

## First divergence (`replay firstdiv`)

```
replay firstdiv <vanilla dir | ours A dir> <ours dir> [--offset N] [--pos-tol M] [--wire-tol S] [--names F]
```
Every stream both dirs hold, each stream's first divergence by frame, then the earliest with a
few records around it. Mode from the first dir (`firstdiv::mode_of`):
- **det** (`det-rand.jsonl` or `det-spawns.jsonl`, no randlog): frames are vanilla's, ours' =
  vanilla's + `--offset` (1).
- **A/B** (`randlog.jsonl`: two of ours' runs): frames are A's, `--offset` 0.
- **window** (anything else: a botfarm/repro/regress window dir with `rand.jsonl` and/or
  `watch.jsonl`, against the replay's `--out` or a regress `last-<pid>` dir): paired by time,
  frames are ours' sim frames.

Streams (one `firstdiv::STREAMS` entry each; skipped with a note when a side lacks the file):
- spawns: `det-spawns.jsonl` (takes, parent, position, reparent, kills: § Spawn stream); det and
  A/B only.
- draws: det = census against ours' randlog; A/B = `randdiff` A/B; window = `randdiff`'s vanilla
  mode (pinned calls per site via `pins.json`; the earliest Missing/Incomplete/Moved/Extra, its
  frame = ours' at that time, then the next sites' firsts) (§ Draw log).
- watch: both dirs' `watch.jsonl` (§ Watch): the first differing entity field (context: its other
  paths that frame, the next entities' firsts) and each static's first differing frame. Windows
  pair as `--by vt` (ours' `vt` on vanilla's `tt`; repro-gf24 r1: ours' `tt` runs 81.7 ms ahead
  of its `vt`), det/A-B by frame + offset (A/B ids through both idmaps).
- wire: per connection (window: vanilla's conn → ours' from report.json `connections`; A/B: same
  conn id), the server→client messages in send order, vanilla's `tap.jsonl` window slice or A's
  `ours.jsonl` against ours' `ours.jsonl`: the first message whose type differs (order), whose send
  time moved more than `--wire-tol` (0.05 s) against the connection's first-message offset (timing;
  the save_gap preroll is in that offset), or past the shorter list (count); context = ±2 sends,
  both sides. Window and A/B only (`firstdiv_wire.rs`).

Not merged in: probes, invoke registrations. A regress run writes `randlog.jsonl` always and
`watch.jsonl` under `RSF_WATCH`, so `firstdiv out/regress/<entry> out/regress/<entry>/last-<pid>`
names the first draw (and watched value) that parts from vanilla. Code: `firstdiv.rs`,
`spawndiff/first.rs`, `statediff/watch/mod.rs` (`firsts`).

## Actions (`replay actions`)

Each report action carries `vanilla_sent` / `ours_sent`: its response keys in send order, as
`[seconds after the action, key]`, through `align::WINDOW` (1.5 s) past the action's window.
`replay actions` prints them merged by time; a send past the window (it counts for no action)
is marked `>`. Default: differing actions only; `--action` picks one or a range, `--all` every
one. Reports written before 2026-11-21 have no lists: re-run the replay.

## Joins (`replay joins`)

`replay joins <run dir> [--tap F] [--span S]` (run dir = `out/regress/<entry>/last-<pid>`; tap
defaults to its parent's `tap.jsonl`): per player join, vanilla's and ours' (paired by userid and
occurrence) Ready on the pins' clock, FinishLoading sends (one per EnterGame) and the frames
after the Ready that carry Entities / GroupEnter / GroupLeave, each as `+dt[phase ms] eN g+N
g-N FL`. Ours' clock start is server.log's `vanilla clock` line; vanilla's Ready is estimated
from the `enter_games_by_user` pin. Vanilla's stamps are raw wall time: when its phases differ
from the `pinned phase` line while ours' equal it, Time.time lagged during the join (the warp),
not a grid bug (livestock-herd: vanilla handled the Ready 69 ms late). Frames are send gaps over
4 ms, so one long vanilla frame can print as two: siege-wire-s3 user 1's `g-140` / `g-88 g+564`
is one `UpdateSubscriptions` (removes then adds, nothing between, a 20 ms stall mid-loop), and
frames-siege-r2 user 1's `g+464 g-43` / `e916 FL` one 34 ms frame (its `frames` record). `--ids`
lists the entities only one side sent within the span, by prefab, each `id+t gGROUP[layer:x,z]
^parent` (the group its Entities carried). Code: `joins.rs`.

## Groups (`replay groups`)

`replay groups <run dir> [--top N] [--prefab S]`: the entities only one side ever sends (ours' ids
through `idmap.json`), by prefab, each with the group it was last sent in. `--steps <vanilla
conn>,<ours conn>`: that connection's subscription steps paired in order; for each that parts, both
sides' enter order as `group:sent` (the snapshot burst ≤50 ms after the step) and the entities only
one side sent per group. A budgeted `Networkable.UpdateSubscriptions` (adds 100) spends each
group's `networkables.Count`, unsent members (`limitNetworking`) included: a step where ours adds
more groups on equal sends means vanilla counts a member it never sends (proj2-pitchsetter conn 2
step 7: 99 sent on both sides, vanilla stops before 272598257). `--passes`: per user (sessions
merged), the subscription passes (frames of `GroupEnter`/`GroupLeave`) ours vs vanilla's pinned
ones (the run's pins.json; the tap's when it has none) on the pins' clock, matched ±0.02 s, with
each unmatched pass's gap to the other side's nearest (+0.125 = one update late), then vanilla's
`subs` gate reads when the capture has them. Code: `groups.rs`,
`groups_steps.rs`, `groups_passes.rs`.

Measured gate (gatherfarm32 probes, `data/probes-subsplit.toml`, repro `data/repro/sub-farport.txt`
on hunt-1 s4's save via `botfarm --save`): a cell change runs SwitchGroup → OnSubscriptionChange →
high-prio adds (enters only), then the limited pass (remove 200 / add 100, IsReceivingSnapshot
false) 0.008–0.1 s later; removes stop at the group where the summed `networkables.Count` reaches
200 (held-item entities the client never gets count), adds run in the same frame; a hit limit
keeps the flag and the next pass is ≥1.0 s later (1.000/1.123 s on the 8 Hz grid). Pass starts
from sends alone are ambiguous: one pass's emission can pause 15 ms (six players, Entities
snapshots between), while high-prio and its limited pass can be 8 ms apart. Unexplained:
vehicles-gunpairing user 0's 7.458 (L335 E0) then 7.566 (L11 E14) — the gate allows a second
pass within 1 s only while IsReceivingSnapshot, and no 1- or 6-bot repro shows it.

## Order canaries (`+rsf.canary`, `regress run --canary`)

`+rsf.canary archetypes=N,resources=N,entities=N,uidbase=K` shifts what a correct port can't
depend on: throwaway archetypes/resources ahead of the real ones (bevy query order follows
archetype ids), freed entity indices reused in reverse (more than 128 in all: bevy buffers
fewer locally), ours' fresh net ids K later (the replay remaps them). `regress run [names] --canary
<default|spec>` replays each entry normally and under the canary: changed numbers are
`ORDER-DEPENDENT` (fail); same numbers but other `ours.jsonl` bytes or draws are `latent` (pass
with a note). Each names the first differing `ours.jsonl` record and the first draw where the runs
part (site, caller, system; both runs use `+rsf.randstack 8`). `default` =
`archetypes=48,resources=8,entities=512`; run `uidbase=1000` separately (ids then differ by design,
so only numbers and draws are compared). Not part of `task regress`; run it once per merge wave.

## World-state diff

### Capture (botfarm, `--save-end`: `end_save.rs`, `idmap.rs`)

A window's end state, vanilla's vs ours, as three files:

| File | Written by |
|---|---|
| `s<n>/window.end.sav` (repro: `r<n>/`) | botfarm: after `rsf.mark end-<n>`, `rsf.mark save-end-<n>` then `server.save` (`Handle::save_to`, as `window.sav`) |
| `<out>/ours.end.sav` | replay `--save-end <vanilla's end .sav>`: `rsf_server::persist::write::to_bytes` (the `+rsf.persist` writer) on the lockstep world (`end_save.rs`) |
| `<out>/idmap.json` | the same replay: `{"identity_for_loaded": true, "net": {"<vanilla net id>": ours}, "uid": {"<vanilla item/container uid>": ours}}` (`idmap.rs`) |

- **When ours saves.** At the `--save-mark` marker (default `save-<to-mark>`, i.e. `save-end-<n>`)
  found after the window's start, else at the window's end, else when the replay ends (`how`:
  `mark`/`end-mark`/`replay-end`). On our clock that is `origin + (mark − vanilla origin)`
  (§ Several sessions); `multi_drive` steps a frame exactly then and writes it once every event
  due at or before that moment has run, and holds the linger open until then.
- **Clocks** (`save_gap.rs`). Vanilla serializes `window.sav` before `start-<n>` (however long
  `server.save` took: 0.02–0.6 s in hunt-2) and its end save ≥ 1 frame after `save-end-<n>`, so
  its timers run longer than the window by both gaps. A window replay therefore boots ours on the
  start save's clocks (`+rsf.clock` = its `harborCrane.time`, vanilla's `Time.time`;
  `+rsf.realclock` = `environment.engineTime`, its realtime) and holds the window shut for the
  measured gap: vanilla's `Time.time` between its two saves minus the marks' span (`preroll`,
  printed as `save gap:`; engineTime when a save has no harbor crane), stepping a frame exactly at
  the opening. With the opening's `Time.time` (pins `frame_origin`) the gap splits: the window
  opens after the start part (load → opening) and the end part (`EndSave::end_gap`, `save-end` →
  the save frame, ~75 ms) runs after the mark, so packets, `tt`-keyed ticks and the save share
  one clock (held whole at the start, every packet ran that much late: turret-flap-s12 0.080 s). At the save it pins `sim::RealTimeSkew` to the end save's realtime − `Time.time`.
  Ours then saves on vanilla's clock to the frame: `harborCrane.time`, `bike.time`, `engineTime`
  equal, loaded `TimeSince`/`TimeUntil` fields one rounding apart (allow-listed at 1 ulp: the
  countdown's start is not saved). Which loaded clocks ours advances: docs/server/PERSISTENCE.md;
  ClockTap's recorded ticks (pins `clock_ticks`) land on this clock by their `Time.time`, so they
  run the measured gap ahead of the packets; per-player frame work (`clocks::frames`: life
  story, TOD) and the relationship queue runs use the pins' clock instead
  (`frames::vanilla_now`, pins `frame_origin`; COMBAT.md § Life story); a capture without ClockTap
  `relations` pins the queue from vanilla's `UpdateAcquaintancesFor` probe records instead
  (`clock_ticks.relation_probes`, `populate::pinned::clock`; no realtime, so `lastSeenTime` is ours'). The end gap is counted before the window, not after its last
  event. Fields vanilla reads from realtime *while* serializing (`loadingTimeout`,
  `researchTimeLeft`: up to ±100 ms off its `engineTime` snapshot) use each entity's own
  serialization realtime in both saves when the capture has SaveClockTap's `save_rt` records
  (`clocks::save_clock`; ≤ 1 ulp left, once 4 ms in repro r1); older captures keep `engineTime`.
- **Warp** (`warp.rs`). Vanilla's `Time.time` falls behind the wall clock in every frame longer
  than `maximumDeltaTime` (hunt-6: 0–7.6 s per ~95 s window, 0.8+ s in a third of them), so wall
  spans overstated its game time and the save gap came out negative (clamped to 0): every
  countdown, need tick, spoil and turret tick ran up to the loss too far. With ClockTap records
  (`tt` per frame) every capture stamp — packets, marks, draws, aim/clock ticks, vanilla's probes
  — is moved onto `Time.time` at load (long frames shrink to their game time; anchored at the
  first frame). The realtime skew still steps from the start save's to the end save's at the save
  (evolving it with the warp changed nothing measured). `--warp false` = the raw wall clock; captures without `tt` records are untouched.
- **Ids.** Entities, containers and items loaded from `window.sav` keep their uid in ours (the
  sav loader registers them, `persist/load.rs`, as `Item.Load` does), so the map leaves out
  identity pairs of anything the save held (`identity_for_loaded`); an id it lacks that the save
  held is itself on both sides. Window-created ids: every pairing the replay made while
  rewriting (`remap.rs`; `remote_ids.rs`: an `entid` line's or RPC's target the sender never
  saw, from another member's view), plus, at the end, each member's views swept with the
  same rules (`Remap::paired` on a copy; vanilla's stream fed on to the window's end): own
  player, containers and items by role, other players by userid, `entity.spawn` replies, else
  prefab + nearest position (2 m; 8 m dropped items); corpses (and a kept same id) only with the
  same dead player (`view::corpse_owner`). Members merge first-come; disagreements
  count as `conflicts`. Last, window-created records still unpaired (vanilla networked them to
  no replayed client: repro r21's placed boxes) pair across the two end saves, same prefab within
  2 m, roots first, then children through their paired parent (`from_saves`); first, one dead
  player's unpaired corpses, when both saves hold as many, pair in uid (death) order within 16 m
  (ragdolls drift: hunt-15 s8). When nearest pairing is done, two or more ownerless roots of
  one prefab left on each side, as many on both, pair in uid (spawn) order if the sides' per-axis
  medians lie within 64 m (`Order::Bursts`: a CH47's gibs and fireballs, veh27 r1), so they
  score as pose diffs instead of missing + extra. Then the contents
  of every paired or loaded record (container by index, item by slot + itemid — storage boxes by
  slot alone, as the diff compares crate loot — its held entity and nested container) pair
  across the saves too (`idmap::pair_items`): a corpse's items, unopened crate loot and their
  position-less held entities reached no client. Held entities pair only this way.
- **report.json `end_save`**: `{vanilla, vanilla_exists, ours, idmap, mark, how, vanilla_unix,
  written{ours_unix, entities, bytes, late}, idmap_counts{net, uid, conflicts, from_saves}}`; botfarm copies
  it into `scenario.json` (`replay.end_save`). botfarm keeps the three files only for diverged
  scenarios (`pruned: true` otherwise).

### Diff engine (`statediff/`)

```
replay statediff <vanilla.sav> <ours.sav> [--idmap idmap.json] [--start window.sav]
    [--allow data/statediff-allow.toml] [--json F] [--schema F] [--names F] [--top N]
    [--report report.json]   # rewrite that replay report's state + state: triage rows
    [--show <vanilla net id | group>]   # one record's leaves beside its pair's / a group's differing ones;
                                        # unpaired: a vanilla-only id's leaves, a group's vanilla-/ours-only ids
replay statediff <vanilla.sav> --roundtrip [--map F] [--server "+k v …"] [--out DIR]   # identity check
replay statediff --ab <ours run A dir> <ours run B dir> [--allow F] [--top N] [--show …]   # two runs of one entry
```
`--ab` diffs two of ours' runs of one window (regress `last-<pid>` dirs, replay `--out` dirs):
A's `ours.end.sav` takes vanilla's column, B's ours'. Ids go A → vanilla → B through both runs'
`idmap.json` (`IdMap::compose`); ids neither map names (loaded, ours-only) keep their own. Use it
when a change moves an entry's state≠: run the baseline and the new binary on the entry (`regress
run -j 2 <entry>` with each), then `statediff --ab` the two `last-<pid>` dirs. With `--watch` it
pairs two runs' `watch.jsonl` the same way.
`--roundtrip` compares `ours.roundtrip.sav` with `vanilla.loaded.sav`: vanilla's save as vanilla's
own `Load(fromDisk)` leaves it (blocks' Reserved1, demolishable decay entities' Reserved2, players
asleep and not Connected, overdue craft tasks unstarted; `statediff/roundtrip.rs`). Test:
`statediff::tests::a_loaded_window_saved_at_once_is_identical` (siege-wire s1/s4 when pinned).
Exit 0 when nothing differs (allow-listed aside), 1 otherwise, 2 on bad input.

- **Leaves** (`tree.rs`): each record re-encoded and walked off the wire with
  `data/schema/26139947/schema.json`: C# field names (`baseEntity.pos.x`), floats as bits, the
  `NetworkableId`/`ItemId`/`ItemContainerId` wrappers tagged as ids. Repeated messages are indexed
  `[n]`, items by slot `[@slot]`; a present all-default sub-message is a `{}` leaf. Groups strip
  indices (`storageBox.contents.contents[].amount`). Not `persist::compare::flatten`: its Debug
  parse drops tuple-struct ids and collapses list elements onto one path.
- **Pairing** (`ids.rs`): `idmap.json` `net` pairs first; an unmapped vanilla id pairs with
  ours' same id when `identity_for_loaded` (default true) and, with `--start`, the id is in the
  window's start save, and only with the same prefab. Unpaired = `<missing>` (vanilla only) /
  `<extra>` (ours only), grouped by prefab. Vanilla's inner ids (parent, held entity, item and
  container uids, …) go through `net`/`uid` (same fallback) before comparing.
- **Compare** (`diff.rs`): leaf by leaf, floats bit-exact with the ulps distance reported (group
  `max_ulps`); groups by (short prefab name, field path), most frequent first, 3 examples each.
  `totals.differences` = missing + extra + differing fields, allow-listed ones apart (`allowed`).
- **Allow-list** `data/statediff-allow.toml`: `[[allow]] prefab, root?, path, ulps?, reason` (`*` =
  prefix; `root` = the record's root parent's prefab; `ulps` bounds a float entry). Entries only
  from evidence: the uptime clocks (`--roundtrip` boots at 0), the 1-ulp re-based timers (Clocks
  above) and the unobserved deep-sea RHIBs (docs/server/VEHICLES.md § Not ported).
- **In the replay report** (`multi.rs`): when `window.end.sav` lies beside `--save` and the run
  wrote `ours.end.sav` (+ `idmap.json`) into `--out`, report.txt gets `== state` (totals, top 20
  groups), report.json `state` (`{totals, groups, allowed}`), and the triage `state:<prefab>.<path>`
  causes (repro = the whole window; skipped when `--until` cut the window). `regress pin` copies
  `window.end.sav` when present; entries get `max_state_diffs` (`state.totals.differences`),
  ratcheted like the others; absent = not checked, and the first `--update` that measures sets it.

Identity check 2026-11-03: every pinned window (out/regress, 23) and botfarm hunt-1's are at 0
differences beside the two uptime clocks (allow-listed); before the persist fixes siege-wire s1 had
760 (NPC players' disk fields, NPC vending stock, cockpit health, oven `cookSpeed`, map markers,
sleepers' life-story/timer fields; PERSISTENCE.md § Disk form). Vanilla's s1 vs s2 saves (same
server, later) differ in positions, flags and time-relative timers that both sides advance over a
window: not normalisation.

## Watch: per-frame entity and statics trace (`+rsf.watch`, `RSF_WATCH`, `statediff --watch`)

Use it to see one value on both sides, frame by frame, without adding a trace line to ours or
writing a one-off vanilla dumper. Off unless a spec is given: one resource lookup per frame (ours).

- **Spec** (one line, both sides; `crates/rsf-server/src/watch/spec.rs`): `;`-separated
  `ids=12668,3606` · `prefab=rabbit,scarecrow` (short names) · `players` · `frames=a-b` ·
  `time=a-b` (`Time.time` s; either end may be empty) · `every=N` · `statics=Type.Member…` ·
  `fields=member.path` (a first segment naming a component type reads off that component). In
  windows `frames` are not comparable across sides (vanilla's `Time.frameCount`, ours' from
  boot): use `time`.
- **Ours**: `+rsf.watch <spec>`, else env `RSF_WATCH` (so `RSF_WATCH=… replay …`, `regress run`,
  `repro run` need no flag). Writes `watch.jsonl` beside `rsf.capture` (the replay's `--out`) at
  the end of each `Sim::step`. Entities: `persist`'s `save` (disk form). Fields and statics come
  from a registry under vanilla's path names (`inventory::submit! { watch::Field | watch::Static }`;
  `rg 'watch::(Field|Static)' crates/rsf-server`). Unregistered names are logged and not written.
- **Vanilla**: `RSF_WATCH=<spec>` in the tap's environment (`repro up`, `tap-run.sh`, det runs;
  `tools/tap/src/WatchTap.cs`). At `ServerMgr.Update`'s end it calls `Save(SaveInfo{forDisk})` +
  `PostSave`, and reads fields/statics with the probe path reader. RandTap drops what the save's
  own hooks write meanwhile. botfarm/repro slice `watch.jsonl` into the window dir.
- **Record** (both sides; tools/replay/src/statediff/watch/load.rs decodes it):
  `{"f":<frame>,"tt":"0x<Time.time f32 bits>","ent":<net id>,"pid":<prefab id>,"save":"<base64 ProtoBuf.Entity>","v":{"<field>":<probe value>}}`
  and `{"f","tt","statics":{"<path>":<probe value>}}`. The records of one frame are consecutive.
  Values are in probe format (PROBES.md § Record). `f` is vanilla's `Time.frameCount`, or its
  det frame under `RSF_DETERMINISM`; ours' `SimTime.frame`. Ours in a replayed window adds
  `"vt"`: vanilla's `Time.time` of the frame (f32 bits, `clocks::frames::vanilla_now`, pins'
  clock), absent while the window is held before its opening.
- **Reading one file**: `replay watch <watch.jsonl | dir> [--ent N,…] [--field P,…] [--static P,…]
  [--all] [--frames a-b] [--t a-b] [--max N] [--bits]` prints one line per record, floats decoded
  (`--bits` adds the hex): `v` fields and statics; `--field` also matches save leaves
  (`baseEntity.pos`), `--all` prints every leaf. `tools/replay/src/decode/`.

```
replay statediff --watch <vanilla watch.jsonl | dir> <ours watch.jsonl | dir> [--by t|vt|frame]
    [--tol 0.05] [--offset N] [--idmap F] [--ab] [--allow F] [--top N] [--json F] [--skip …]
    [--around N | --series all|diff [--max 200]] [--ent <vanilla id>] [--field <path> | --static <path>]
```
- Pairing: `--by t` (default) puts each vanilla frame against ours' last frame at or before its
  `tt`, at most `--tol` s earlier (exact under `+rsf.framegrid 1`). Ours' `tt` is vanilla's
  `Time.time` (`clocks::vanilla::time`), not `SimTime`: from the opening ours' clock runs
  `open − origin + lag` ahead, ~0 since the end gap runs after the mark (§ Clocks; ~70 ms before
  on ai11/ai12, and still in captures without `frame_origin`). Ports comparing restored vanilla
  timestamps with the clock read `clocks::vanilla::time` (Gen2 brains do). `--by vt` does the
  same on ours' `vt` (`clocks::frames::vanilla_now`; held frames never pair; ours without `vt`:
  as `t`). `--by frame` uses ours' frame =
  vanilla's + `--offset` (det runs). Ids go through `--idmap`, defaulting to `idmap.json` beside
  ours' file, then to identity.
- Compared as in § Diff engine: statediff's leaves, ulps and `data/statediff-allow.toml` (root =
  the record's own prefab). Fields (`@path`) and statics count only when both sides recorded them.
- Prints the first differing (frame, entity, field) overall, the first per entity (with the
  frame's other differing paths), a per-field summary (frames differing, max ulps, first), and
  per static its first differing frame and how many differ. Exit 0 = equal, 1 = differs, 2 = bad
  input.
- **Series** (`watch/series.rs`): one value per paired frame on both sides, `!` on unequal ones,
  headed by `N of M paired frames differ, first f… last f…`. Target: `--static <path>` (with or
  without `@`), else `--ent` (default: the first differing entity) + `--field` (default: its first
  differing path; any leaf, e.g. `baseEntity.pos.y` or `@FSMComponent.CurrentState.Name`). Range:
  `--around N` (±N paired frames of the first difference), `--series all` (every paired frame) or
  `--series diff` (only differing frames); at most `--max` (200) lines, the rest counted.
- **Ours-only fields** show in a series but are never diffed (vanilla has none): `rsf.pinned` =
  which replay pins drive the entity (`puppet` animal/NPC poses, `track` recorded rigid-body
  poses, `updates`/`stationary` a vehicle's recorded UpdateClients/Reserved7; empty = ours' own
  sim; `watch/pinned.rs`). Add `fields=rsf.pinned` before blaming a port for a puppet's value.
- `SpawnHandler.Instance.SpawnGroups.Count` (`spawn_group::tick::spawn_handler_count`) = registered
  groups + IndividualSpawners, as vanilla's list; it read 0 outside lockstep before 2026-11-19.
- Gotchas: vanilla samples mid-frame (after ServerMgr.Update; ours at step end), so a field
  written later in vanilla's frame shows one frame late. Expect `±1` frames before you suspect a
  port. Save may call probed functions, which adds probe records to a watch-on capture.

## Data for the full gate (copy from the Windows box)

`task gate` skips a corpus replay whose files are absent; on a box with only 26139947 data it
runs tests, clippy and `task regress`. For all four, copy into `out/` (whole directories):
- `out/corpus/2026-10-24-vanilla-build-realclient-1/`, `…-2/` (b1, b2)
- `out/corpus/2026-10-27-vanilla-m5-realclient-1/` (m5: tap.jsonl + server.log)
- `out/corpus/2026-10-19-vanilla-gather-realclient/` (gather) and 25675327's data:
  `out/m2/proceduralmap.1000.12345.289.{map,sav}`, `out/truth/25675327/`,
  `out/physics/25675327/colliders.bin`, `out/building/25675327/` (placement.json, extra.json)
- 26139947 defaults, already on Linux (`task truth m2:sav bake:all`): `out/m2-26139947/`,
  `out/truth|physics|building|combat|climate|occlusion/26139947/`

Ignored tests (`task server:vanilla`) additionally read `out/tap/25675327/tap.jsonl`,
`out/tap/m2-vanilla/`, `out/tap/m2-spectator/`, `out/maps/proceduralmap.1000.12345.289.map`.

## Status (2026-10-24, out/corpus/2026-10-24-vanilla-build-realclient-2, moderator session)

`task replay:new N=2 -- --server "+moderatorid 76561199362959075"` (vanilla's users.cfg made
the user a moderator; the capture does not carry it). 1 life, 116 actions: 0 differ (was 62),
none unmapped (was 28), `note.inv` 27 of 27 (was 12), 0 corrections (was 1,434: ShouldIgnore,
docs/antihack/ANTIHACK.md). Ported for it: `inventory.give*` + chat, player-only held entities,
storage inventories and the TC loot panel/deposit, the player capsule (workbench triggers),
replay remapping of `CreateBuilding.entity` and loot-panel containers. Allow-listed: AdminUI
JSON, deferred vehicle/NPC children coming into view, belt temperature refreshes. Since M4 W1 the
TC's own updates match vanilla's (docs/server/PRIVILEGE.md), and since M4 W2 the AK's 4
CLProject/OnProjectileUpdate match without allow-list entries (docs/server/COMBAT.md; neighbour
cancellation equates `(held)`/`(target)` roles); still 0/116.

## Status (2026-10-24, out/corpus/2026-10-24-vanilla-build-realclient-1, `task replay:new N=1`)

1 life, 144 actions: 0 differ (was 17), none unmapped, `note.inv` equal to vanilla's (55), 0
corrections. Ported for it: torch Ignite/fuel/heat (the `fire` impact), eating, the hammer,
`UpdateItem` after a drop, the collectibles' worm rolls and the tree's last-hit coin (pinned).
What the allow-list still takes: the player's cold damage ticks, the bandit camp's turrets, NPCs — a Halloween scarecrow with its
chainsaw/beancan (spawns and destroys), a scientist's m92 and chatter, a horse's saddles —,
`updatemodifiers`, `client_clearteam`, the DoPlace/quality-update container refreshes.

## Status (2026-10-19, out/corpus/2026-10-19-vanilla-gather-realclient, `--life all`)

Life 1: 2 of 64 actions differ, none unmapped, `note.inv` equal to vanilla's (27). Life 2: 5 of
139 differ (7 before M5 W4's medical tools and dropped-item physics, docs/server/METABOLISM.md;
8 before WorldItem's `UpdateItem`), none unmapped, `note.inv` 60 of 61. Every collectible pickup maps and matches (hemp →
cloth → bandage/gloves crafts included), and so do the seed and foundation DoPlaces and the
foundation's DoUpgradeToGrade (docs/server/BUILDING.md). The differing rest: animals/NPCs (a boar's destroy, the bear's
`client_setjustattacked(other)`, an NPC's flashlight/m92, the bear's wounding), and the bandage's
`UseSelf` missing vanilla's second belt UpdatedItemContainer 0.38 s later (item temperature
refresh). The dropped cloth's pickup and the respawn's containers now match. Since the animal
pins (docs/server/ANIMALS.md): life 1 1/64 (the NPC's flashlight), life 2 0/139 — the bear's
bites on the player (its wounding) and on a squirrel match; one boar destroy stays allow-listed
(pinned visibility is approximate).
