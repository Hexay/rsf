# Combat: fireballs and powered tools

Part of docs/server/COMBAT.md (explosives, `FlameExplosive`, `weapons::radius_damage` there).

## FireBall (`weapons::fireball`, `fire_pins`)

- Impacts (explosive 5.56's `fireball_small`): `InvokeRepeating(Think, Random(0, 1), tickRate)`
  from its spawn, `Think` stationary when it has not moved, then `DoRadialDamage` (heat
  `damagePerSecond × tickRate`, `SetJustAttacked` on every target each tick — no throttle). Pins
  `fireballs`: its first stationary `Think` is the periodic `Client_SetJustAttacked` series in the
  stationary snapshot's lag window (the snapshot trails it by up to a Network run), timed from the
  impact's client packet (the spawn snapshot trails that too).
- Spread: `TryToSpread` spawns `spreadSubEntity` 0.25 m up, flung off a 45° cone at 5–8 m/s, at the
  parent's generation + 1 (`SendMessage("SetGeneration", float)` does reach the `int` overload:
  vanilla's spread rolls fail at 0.83 for a grandchild). `DoRadialDamage` skips vehicles but siege
  weapons (×0.2) and NPCs when `ignoreNPC`. A splashed fireball goes out past `waterToExtinguish`
  (`liquid::splash`).
- Load: a fireball restored from the save runs `ServerInit` again (`lifecycle::server_init`), as
  vanilla's load does.
- Window pins (tools/replay `fire_saved`; every `FireBall` prefab, flamethrower ones included,
  `fire::is_fireball`): `saved_fireballs` = per saved uid one `Think` (the strongest 0.5/0.3 s
  `Client_SetJustAttacked` grid among entities within 2 m, assigned greedily so neighbours split
  a victim's grids) and the destroy time; `fireball_spreads` = fireballs born 0.25 m above where a
  fireball older than 1 s last lay (not its spawn: a parent rolls 1.5–5 m first), with their rest
  and lifetime; they leave `fireballs`, so an impact or heli death cannot take one.
- With vanilla's probes every fireball pin (saved, impact, spread) gets `think` = its first
  `FireBall.Think` record (`probe_fire.rs`; a `Think` hidden in a capped second restored), which
  replaces the wire estimates (a saved fireball may have no grid at all). `IsStationary` is read
  off the probes too: a pin's `rest_at` (pins' clock, so an impact of ours a frame off vanilla's
  still rests on its grid) = midway between its last `Think` without a `DoRadialDamage` under it
  and its first with one (the snapshots' `rest_after` only bounds it, ~0.5 s late), and
  `fireball_unrest` (uid → pins'-clock `Think`s) = later `Think`s without one, where vanilla's
  PhysX nudged the resting ball (dropped items landing on it); ours skips the heat there
  (`fire_pins::unrest`). Both are replay-only pins of PhysX settling, which no seed reproduces;
  live, ours rests by its own body (`fireball::rolled`, `pos == last_pos`).

## FlameThrower (`weapons::flamethrower`, `flame_tick`; truth fields `truth::flamethrower`)

`SetFiring` (costs 1 fuel), `DoReload` (low grade), `unload_ammo`, the 0.15 s `FlameTick` — fuel
by `fuelPerSec`, a network update, a 0.3 m SphereCast along the body ray, two
`DamageUtil.RadiusDamage` (`weapons::radius_damage`; owner spared, extended LOS; players
×`playerDamageMultiplier`), a fireball (creator = owner) every 0.45 s past 1.1 m (in a replay with
`fireballs` pins only a pinned one), condition. Fuel goes out as the primary magazine's contents
and the item's `ammoCount`. Sim time for vanilla's `realtimeSinceStartup`; no NPC owners.

## Chainsaw and jackhammer

- `Chainsaw` (`weapons::chainsaw`, `chainsaw_fuel`; truth fields `truth::chainsaw`): engine
  `On` / attack `Busy` (`VerifyClientAttack` needs both) through `Server_StartEngine` (0.25 s of
  fuel, `engineStartChance` draw at site `Chainsaw.Server_StartEngine`, on after 3 failures),
  `Server_StopEngine`, `Server_SetAttacking`; 1 s `EngineTick` (0.05) / `AttackTick`
  (`fuelPerSec`) → `ReduceAmmo` (empty stops the engine); holstering stops it; `DoReload` only
  1.125–9 s (`reloadDuration` × ¼…2) after the client's `Reload` signal; hits set
  `Reserved8` flesh / `Reserved7` wood / `Reserved6` else, cleared 0.5 s later; `unload_ammo`;
  fuel saved as the primary magazine. A scarecrow's (`chainsaw_npc`) starts as it is equipped,
  burns no fuel, and is `Busy` from `ServerUse` until `attackSpacing + 0.5` s later.
  `CollectedForCrafting` (also the flamethrower's) is not ported.
- `Jackhammer` (`weapons::jackhammer`): `Server_SetEngineStatus` (unguarded) = `Reserved8`, off on
  holster.
