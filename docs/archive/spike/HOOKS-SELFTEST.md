# Hook layer self-test — real Harmony patches → wasm mod → commands

> Archived 2026-11-24: the Harmony-bridge track stopped 2026-10-17; a measured record only.
> Code (crates/rsf-host, bridge/, mods/, wit/) deleted 2026-12-10; it lives at tag `archive/harmony-mvp`.

Question: do the three MVP hooks fire from real game code, reach a wasm mod, and have its
answers and commands applied on the main thread?

Ran (runner and task deleted; git history): `task selftest` (`tools/spike-run.ps1 -Mode selftest`; boots a size-1000 world, ~minutes;
undeploys itself afterwards). Code: `bridge/src/{Bridge,HookTable,GamePatches,CommandApplier,SelfTest}.cs`.

## Hook targets (build 25675327, read from decompile)

| Hook | Patch | Note |
|---|---|---|
| `on-player-connected` | postfix `BasePlayer.PlayerInit(Network.Connection)` | `c.userid`, `c.username` |
| `on-entity-spawned` | postfix `BaseNetworkable.Spawn()` | overrides chain to it; `net.ID.Value`, `PrefabName` |
| `on-entity-take-damage` | prefix `BaseCombatEntity.Hurt(HitInfo)` | `BasePlayer.Hurt` calls `base.Hurt(info)` after its own adjustments; false = cancel, `damageTypes.ScaleAll` = scale |
| bridge tick | postfix `ServerMgr.Update` | always patched; drains commands, polls `rsf/mods/` every 2 s |

A hook is patched only while some healthy mod lists it in `hooks()`; a faulted mod drops out at
the next poll.

## Result — 2026-10-17, one run

| Check | Result |
|---|---|
| Hooks patched from mod subscriptions | `0x7` (all three) |
| `Hurt` with no attacker | cancelled by the mod; health unchanged at 150 |
| `Hurt` 10 with an attacker | 5 taken — mod's 0.5 scale applied |
| Spawn hook from real `Spawn()` | fired for both test boxes, mod's log commands applied |
| Connect hook body (synthetic `Connection`) | mod queued chat + spawn; the spawn command created a real box at (1,2,3), which fired the spawn hook again |

## Bug found on the way

Applying a command can fire hooks (spawn → `on-entity-spawned`) that queue more commands into the
host buffer while C# was iterating a pointer into it. `RsfHost.DrainCommands` now copies out and
clears before applying anything.

## Not covered

- The `PlayerInit` Harmony patch itself — needs a real client (`RustClient.exe`, `client.connect
  127.0.0.1:28915` with `server.secure 0`) or the future headless client.
- Hook cost during world load (every spawn crosses into wasm while `entity-spawned` is subscribed).
- Hot reload of a changed `.wasm` in a running server (code path exists, unexercised).
