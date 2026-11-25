# rsre emit over the ECS: a hand-port bug finder

Design: DESIGN.md. Pilot on rsf-io: PILOT.md. Build 26139947.
Reproduce: `tools/emit-vectors.sh [<suite>…]`, then
`cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture`. Run the
test locally, because it includes the untracked out/emit/rsf-server-vectors. Pass `RSF_EMIT_DIRS` for
the same suites you emitted.

## What it does

`tools/emit-vectors.sh` emits every vanilla fn the `data/vectors/server` suites name. That is 533
fns, 516 of them free of `todo!`. A script hint table picks overloads by the vectors' recorded args.
The generated code goes into `out/emit/rsf-server-vectors/` and stays untracked until the user
approves committing it.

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
- `isinst` / `castclass` check the type by vanilla name: the ROOTS list plus `deployable::ctx::is`.
- Rules:
  - A vanilla method call goes to its tagged `#[hit]`/`#[port]` fn, because callees compare by
    probe record.
  - Engine getters and fields read the ECS without a probe, because vanilla records none for them.
  - An `[AggressiveInlining]` callee is computed in place, because vanilla records no call for it
    (static `HasPlayerFlag(flags, f)`).
- Vector3 and Quaternion args decode as the hand invokers decode them.

## Results (82 suites, 532 fns with an emitted invoker, 3290 vectors)

| | pass | fail | skip |
|---|---|---|---|
| hand port | 2404 | 380 | 506 |
| emitted body | 407 | 17 | 2866 |

Emitted and hand both pass 405 vectors. Only the emitted body passes 2, and only the hand port
passes 1999, almost all of them skips. The binding covers BaseNetworkable, BaseEntity,
BaseCombatEntity, BasePlayer flags, Transform and net. These are the top skip causes, by vector
count:

| vectors | cause |
|---|---|
| 352 + 24 + 18 | an argument that is a non-entity reference (`info`, `from`, `msg`: HitInfo, RPCMessage): `H` has no such handle |
| 179 | `Transform.hasChanged` |
| 135 | a `this` that is not an entity (AI components: PatrolHelicopterAI, AIHelicopterAnimation, brains) |
| 64 | a parameter or return with no Rust type |
| 287 | PatrolHelicopterAI / AIHelicopterAnimation / HelicopterTurret members (the 10 in the top 40) |
| 34 + 33 + 24 | `TimeWarning.New`, `Time.realtimeSinceStartup(AsDouble)` |
| 24 each | BaseMountable / BaseVehicle mount points, `WaterLevel.GetWaterAndTerrainSurface` |

## Hand-port findings

| # | fn | finding | status |
|---|---|---|---|
| 1 | `BaseCombatEntity.set_health` | never ran the base `OnHealthChanged` for a type without an override | fixed: fix-healthchanged |
| 2 | farm `BaseCombatEntity.Heal` | re-implemented the setter with `f32::clamp(0, max.max(0))`, not `Mathf.Clamp` | fixed: fix-healthchanged |
| 3 | `NPCAutoTurret.Ignore` (`clocks/sentry/scan.rs`) | also requires our `Npc` marker; vanilla tests the class only (`ScientistNPC` / `BanditGuard`), so a restored ScientistNPC is targeted | fixed: fix-sentryignore |
| 4 | `BaseCombatEntity.MaxHealth` | three implementations (`health_port`, `privilege::decay`, `clocks::decay`), each missing some of the saved override, module item condition, balloon, player and NPC overrides | fixed: fix-maxhealth (`combat::max_health`) |

One emitted fail remains, Heal. It passes once finding 1 lands.
