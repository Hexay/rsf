# rsre emit over the ECS: a hand-port bug finder

Design: DESIGN.md. Pilot on rsf-io: PILOT.md. Build 26139947.
Reproduce: `cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture`
(`RSF_EMIT_DIRS` narrows the suites); `task emit:gen` first when the suites or the binding changed.

## What it does

`task emit:gen` emits every vanilla fn the `data/vectors/server` suites name, plus the live wrappers'
(DESIGN.md § Committed), into the committed `crates/rsf-server/src/emit/generated/`. A script hint
table picks overloads by the vectors' recorded args.

The test runs every vector twice: once through the hand port, and once with each emitted fn's
invoker swapped in (`ServerPort::with_emitted()`). The binding routes every callee to its hand
port, so each run tests one vanilla body against its hand port, with every callee held fixed. The
output reads like this:

- `HAND-BUG? <fn>`: the emitted body passes a vector the hand port fails. This is a hand-port bug
  candidate, either in its value or in its callee trace.
- `EMIT-FAIL <fn>`: only the hand port passes. This is a binding or emitter bug.
- `SKIP <n> <cause>`: skip causes, ranked.

## Handles

`crates/rsf-server/src/emit/bind/`: `EcsCx<'w> { world: &'w mut World }` implements the generated
`T_<Type>` traits it binds. `Core::R` is `H`:

- `H::Ent(Entity)` is any vanilla entity, `H::Null` is `null`, `H::Str` is a string literal.
- `H::Tf(e)` is `e.transform` / `_transformHandle`. It reads the same frame the hand ports read
  (`entity::bounds`), and the direction getters use `rotate_native`.
- `H::Net(e)` is `e.net`, `H::Group(e)` is `net.group`, `H::Subs(e)` is the group's subscribers,
  and `H::Conn(c)` is `net.connection`. Each `Ret` encodes as the hand port typed it.
- `H::Hit(i)` is a `HitInfo` arg the cx holds (`EcsCx::hold_hit`): the emitter gives HitInfo
  params the `Hit` kind (`EmitCommand.ValueRefs`), the harness decodes them as the hand invokers
  do, and calls that take one borrow it beside the world (`bind/vehicle.rs`).
- Engine state ours has no field for reads the vector's pre value (`EcsCx::seed`):
  `transform.hasChanged`, as the hand invoker does.
- `isinst` / `castclass` check the type by vanilla name: the ROOTS list plus `deployable::ctx::is`.
- Rules:
  - A vanilla method call goes to its tagged `#[hit]`/`#[port]` fn, because callees compare by
    probe record.
  - Engine getters and fields read the ECS without a probe, because vanilla records none for them.
  - An `[AggressiveInlining]` callee is computed in place, because vanilla records no call for it
    (static `HasPlayerFlag(flags, f)`).
- Vector3 and Quaternion args decode as the hand invokers decode them.
- A class with no hand impl gets its fields generated (`field_bind.rs`) through the harness's member
  paths (`watch::Field`, `bind/part.rs`), and a component `this` is `H::Part(host, at)`.
  - Not independent: the harness restores a vector's `pre` and reads its `post` through those same
    paths, so a wrong path mapping cancels out on the emitted side and can't show as a
    disagreement. The finder counts such runs apart (`via registry`); only the other passes and
    emit-only vectors check the hand port independently.
- A by-value `this` (a plain class: no net id, no `at`) is `H::Obj` (`bind/obj.rs`): its fields
  read the vector's recorded `pre`, not a member path, so these runs check the hand port
  independently. A field write goes into the cx's copy for the body's later reads; the node's post
  isn't compared, so such a run counts apart (`via registry`).
- In a trait the hand binding doesn't implement, a call member whose static target has a clean
  emitted body runs that body (`field_bind.rs`, through `Core::routed`, which EcsCx records as the
  callee's `+rsf.trace` entry). A hand-implemented trait routes such a member itself, if at all.
- A Gen2 brain part's field (`brain::vector::PARTS`) goes to its owner's `read`/`set`
  (`part_get_of`), as the bench restores and observes it, not to the registry.
- A ProtoBuf message is `H::Msg` over rsf-proto's structs (`proto_bind.rs`, `bind/msg.rs`); a
  `SaveInfo` arg is `H::Save`. A base `Save` call is ours' whole flat save, untraced, so a Save
  vector checks the override's own writes against vanilla's whole msg.
- A known harness gap on the hand side is an `ARTEFACT`, not a `HAND-BUG?` (`tests/emit_vectors.rs`
  `ARTEFACTS`): `ArrowWeapon.ForceSendMagazine`'s hand invoker takes no SaveInfo, so it reports no msg.

## Results (82 suites, 532 fns with an emitted invoker, 3290 vectors)

| | pass | fail | skip |
|---|---|---|---|
| hand port | 2407 | 377 | 506 |
| emitted body | 485 | 181 | 2624 |

Vectors both pass: 485 (409 before this round of binding, master 101ad4770). Hand only: 1922
(1998 before). Emit only: 0. Every emitted fail is a vector the hand port fails or skips too
(no `EMIT-FAIL` line). The binding covers BaseNetworkable, BaseEntity, BaseCombatEntity,
BasePlayer flags, Transform and net, HitInfo, the modular-car damage calls and the player
turret's target. These are the top skip causes, by vector count:

| vectors | cause |
|---|---|
| 185 | a `BaseNetworkable.SaveInfo` arg (39 Save fns; needs a proto binding and their classes' fields) |
| 135 | a `this` that is not an entity (AI components: PatrolHelicopterAI, AIHelicopterAnimation, brains) |
| ~180 | PatrolHelicopterAI / AIHelicopterAnimation members (`destination`, `lastPosition`, `_currentState`, …) |
| 64 | a parameter or return with no Rust type |
| 53 | `BaseVehicle.Hurt`: no tagged port (car-sim is porting it) |
| 49 | `BaseEntity.StartSetFlags` (a `FlagsUpdateScope`) |
| 26 | `BaseModularVehicle.ModuleHurt`'s base body: no port |
| 16 + 7 | an RPCMessage / LoadInfo arg |

## Hand-port findings

| # | fn | finding | status |
|---|---|---|---|
| 1 | `BaseCombatEntity.set_health` | never ran the base `OnHealthChanged` for a type without an override | fixed: fix-healthchanged |
| 2 | farm `BaseCombatEntity.Heal` | re-implemented the setter with `f32::clamp(0, max.max(0))`, not `Mathf.Clamp` | fixed: fix-healthchanged |
| 3 | `NPCAutoTurret.Ignore` (`clocks/sentry/scan.rs`) | also requires our `Npc` marker; vanilla tests the class only (`ScientistNPC` / `BanditGuard`), so a restored ScientistNPC is targeted | fixed: fix-sentryignore |
| 4 | `BaseCombatEntity.MaxHealth` | three implementations (`health_port`, `privilege::decay`, `clocks::decay`), each missing some of the saved override, module item condition, balloon, player and NPC overrides | fixed: fix-maxhealth (`combat::max_health`) |

Duplicate stores the binding has to pick between (each is one vanilla member ours keeps twice):

| member | ours | status |
|---|---|---|
| `isCallingUpdateNetworkGroup` (`TryScheduleUpdateNetworkGroup`, `TransformChanged`) | a player's `PendingGroupUpdate` (`entity/network.rs`) and everyone else's invoke (`entity/position_net.rs`); two `TransformChanged` ports | navwire unifies it; the binding splits players from the rest |
| `Time.realtimeSinceStartup` | `events::heli::realtime`, `fireball_merge::realtime`, the turret, vending and Gen2-brain envs | one fn, `sim::realtime` (`real_time` at `determinism::start::time`). `autoturret::realtime` is vanilla's other member, `realtimeSinceStartupAsDouble`. Open: `notify::contacts*` take `real_time` at `SimTime`, not at `Time.time` |
| `BaseEntity.creatorEntity` | `CreatorEntity`, vehicles' owner entry, explosives', siege's `Creator` | open; the binding reads `CreatorEntity` |
| `Time.time` | `determinism::start::time` (fixed-step and lockstep aware, what replays use) and `SimTime::seconds` | open; the binding reads `determinism::start::time`; the hand ports below read `SimTime::seconds` |
| `Vector3Ex.Distance2D` | `rsf_unity::unity::distance_2d` (tagged) and `events::heli::flight::distance_2d` | same math today (f64-wide sqrt); the binding calls rsf-unity |

Hand ports that read `SimTime::seconds()` where vanilla's method reads `Time.time` (`xref callers
UnityEngine.Time::get_time` against each site's `/// port:` tag; a first pass, helper fns without a
tag aren't listed): `BaseCombatEntity.MakeNoise`, `.get_TimeSinceLastNoise`,
`.get_SecondsSinceAttacked`, `.Hurt`, `.SetJustAttacked` (`combat/health_port.rs`, `combat/hurt.rs`);
`BaseNetworkable.GetNetworkTime` (`entity/networkable_port.rs`); `PlayerInventory.IsBirthday`;
`BasePlayer.SetServerFall`; `TreeEntity.OnAttacked`; `RespawnableLootFridge.StartLootRefreshCountdown`;
`LootContainer.StartLootRefreshCountdown`, `.GetLootCountdownTimeRemaining` (`loot/`);
`DecayEntity.ServerInit`, `.DecayTick`, `.OnDecay` (`privilege/decay.rs`); `BaseEntity.ForceUpdateTriggers`,
`TriggerHurtNotChild.OnTick` (`vehicle/hurt.rs`); `BaseVehicle.ServerInit`.
Rebinding `Time.time` from `SimTime::seconds` moved no vector: on every vector the finder reaches the
two clocks agree (no fixed step or lockstep start frame in force), so it can't tell these ports apart.

fix-clock moves the reachable ones to `determinism::start::time`. Under lockstep `SimTime` runs from
boot, not the start frame, and a hurt inside `clocks::fixed::each_step` reads the step's `fixedTime`.
Each store moves with all of its readers:

- `lastAttackedTime` / `lastDealtDamageTime`: `Hurt`, `SetJustAttacked`, `get_SecondsSinceAttacked`,
  the gibbed car's `attacker_dealt_damage` and the bradley scientists' read. The Gen2 brain's
  `on_brain_clock` converter is dropped.
- The animal brains' clock, `clocks::vanilla::time` (Gen2 FSMs and blackboards read `Time.time`):
  it ignored lockstep and now returns `determinism::start::time` under it, so a window's `Shift` is
  the only conversion left between the two (`clocks::vanilla::at`).
- `MakeNoise` / `get_TimeSinceLastNoise`, `TreeEntity.OnAttacked`'s `lastHitTime`, `DecayEntity`'s
  `lastDecayTick`, `PlayerInventory.IsBirthday`, the `ServerFall` invoke's clock, the vehicles'
  `UpdateClients` cadence (`BaseVehicle.ServerInit`, `vehicle::frame`), and the hurt triggers'
  enter, activation and tick times (`vehicle/hurt.rs`; the physics-step grid stays on `SimTime`).

fix-contactsclock does the same for the RelationshipManager (`notify/contacts*`):

- `lastSeenTime` (set_seen, the acquaintance runs, load) and the save's and sends'
  `timeSinceSeen` read realtime at `Time.time`. A disk save's fallback realtime is the frame's,
  not `info.time`'s, so load → save round-trips (`tests/server/unit/notify_contacts_clock.rs`).
  The recorded-save lookups (`save_clock`, `contacts_clock`) still match on the save's time.
- `lastAcquaintanceUpdate` (a `TimeSince`: `Time.time`) and the `SendRelationships` invoke.
- `lastMugshotTime` was on `SimTime`. Vanilla's is realtime, so a first mugshot's age now counts
  the realtime skew too.

Left alone:

- Dormant: `GetNetworkTime` has no caller.

fix-clocks (2026-12-01) closes those two and sweeps the rest (research/clocks-handover.md):

- `SaveInfo::game_time` / `::real_time` are `cachedTime.Time` / `.RealTimeSinceStartup`:
  `SaveInfo.time` stays `SimTime`'s, and lockstep maps it by frame. The loot countdowns stamp and
  read `Time.time` (`loot/refresh.rs`, `loot/fridge.rs`) and save against `game_time`
  (`tests/server/unit/loot_countdown_clock.rs`); the recorded-countdown paths stay on the pins' clock.
- `TreeEntity.DoBirds` reads `sim::realtime`; a window's standing `nextBirdTime` lands on it.
- Every other ported vanilla read of `realtimeSinceStartup` that read `SimTime` now reads
  `sim::realtime`, and a few `TimeSince` sites read `start::time` (handover § Sites).
- Still open: `SaveInfo.time` on the wire (`baseEntity.time`, `mortarCooldown`, train/crane time)
  and `persist::clocks`' `LoadedAt`, the antihack violation stamps, `BasePlayer.lastWoundedStartTime`
  (shares `wounding.started` with `secondsSinceWoundedStarted`).
