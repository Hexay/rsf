# rsre emit: core binding (BaseEntity / BasePlayer over the ECS)

Design: DESIGN.md. Pilot on rsf-io: PILOT.md. Build 26139947.
Reproduce: `tools/emit-core.sh`, then
`cargo test --profile sim -p rsf-server --features emit --test emit_vectors -- --nocapture` (run it
locally, because it includes the untracked out/emit/rsf-server-core).

## Subsystem

The core vector sets: `data/vectors/server/core-{entity,entity2,entity3,bag,player,player2,player3}`.
They hold 89 vanilla fns on BaseNetworkable, BaseEntity, BaseCombatEntity, BasePlayer,
BaseMountable, DecayEntity and SleepingBag. All of them have wired hand ports, and every vector
passes through the hand port. `tools/emit-core.sh` emits every fn these sets name (89 of 89, all
free of `todo!`) into `out/emit/rsf-server-core/`. Generated code stays untracked until the user
approves committing it.

## Handles

`crates/rsf-server/src/emit/bind/`: `EcsCx<'w> { world: &'w mut World }` implements every
generated `T_<Type>` trait it binds. `Core::R` is `H`:

- `H::Ent(Entity)` is any vanilla entity reference. `H::Null` is `null`. `H::Str` is a string literal.
- `isinst` / `castclass` check the type by vanilla name: the ROOTS list plus the
  `deployable::ctx::is` kind map.
- Each member goes to the hand port that owns the state. The binding never holds state of its own.
  - Flags go through `base::flags` / `flags_port`.
  - Health and lifestate go through `health_port` / `hurt`, which handle players and non-players.
  - Player flags go through `player_flags`.
  - Parents go through `networkable_port`.
  - `Time.time` comes from `SimTime`.
- A call to a probed vanilla method goes to its tagged `#[hit]`/`#[port]` fn, never to an untagged
  helper. The vector check compares callees by their probe records (`GetParentEntity` through
  `hierarchy_port` recorded nothing).
- A callee that vanilla inlines records no call, so its binding computes the result instead of
  calling the port. One case so far: the static `HasPlayerFlag(flags, f)`, which is
  `[AggressiveInlining]`.

`emit/harness.rs` turns `table.rs` into vector invokers. Arguments decode as the hand invokers
decode them, and returns encode as theirs do. Each emitted call opens its fn's `+rsf.trace` record,
the way `#[port(this = …)]` does, so callees nest under it. An `emit-unbound:` or emitter `todo!`
panic is a skip. `ServerPort::with_emitted()` swaps in the emitted invokers.

## Results

| measure | value |
|---|---|
| fns emitted / without `todo!` | 89 / 89 |
| vectors (all pass through the hand port) | 193 |
| emitted body passes | **76** |
| emitted body fails | 2 (one cause, below) |
| emitted body skips (unbound member or unrunnable signature) | 115 |
| fns where the emitted body passes every vector | 26 |

The emitted bodies bind 13/29 members of BaseCombatEntity, 8/33 of BaseEntity, 4/19 of
BaseNetworkable and 13/76 of BasePlayer. These are the skip causes, by vector count:

- `Component.get_transform()`: 11. Transform is not a handle yet.
- `BaseNetworkable.net`: 8. `UseParallelSaves`: 7.
- `BasePlayer.userID`: 5. `entitySlots`: 5.
- Four vectors whose signatures take a Vector3 or Quaternion (`set_ServerPosition`, `set_ServerRotation`,
  `set_LastAttackedDir`). The table's kinds have no Unity value decoder yet.
- The rest are single player fields (`modifiers`, `modelState`, the stall times, …).

## Hand-port findings

The emitted bodies brought up three things in the hand ports. All three are recorded here, not
fixed on this branch.

1. **`BaseCombatEntity.set_health` (`combat/health_port.rs`) never calls `OnHealthChanged`** for a
   type with no override. Vanilla's setter always calls it (`if (isServer && _health != num)
   OnHealthChanged(…)`). The `hurt::set_health` dispatch reaches only the overrides (vehicles,
   balloons, cars), and `state::set_any_health` reaches the player path. The base method is empty,
   so state is identical, but the callee trace differs. This is the 2 emitted Heal fails:
   vanilla's call 0 is `BaseCombatEntity.OnHealthChanged`, ours `GetSubscribers`. The hand Heal
   passes only because `deployable/farm/animal.rs` calls `on_health_changed` itself, which
   duplicates the setter. A fix belongs in `health_port::set_health`, with a regress A/B.
2. **The farm Heal clamp (`deployable/farm/animal.rs` `heal`)** uses
   `f32::clamp(0.0, max.max(0.0))`. `Mathf.Clamp(v, 0, max)` returns `max` when `max < 0` and `v`
   when `max` is NaN. Ours returns 0 in both cases. The cause is point 1: this fn re-implements
   the setter, which already has a `mathf_clamp`. Routing it through `health_port::set_health`
   fixes both.
3. **The static `HasPlayerFlag` gotcha** is already in `player_flags.rs`. The binding had to learn
   it too.

## Next

- Bind Transform (`get_transform`, `ServerPosition`) and `net` / `UseParallelSaves`: 26 skips.
- Decode Vector3 and Quaternion args in the table (4 skips).
- Fix finding 1 in the hand port. Then Heal passes on both sides.
