# Oxide plugin host handover

Worktree convention /srv/agents/work/rf-plugins5. Facts: docs/server/PLUGINS.md, PLUGINS-SOAK.md (soak method),
PLUGINS-HOOKS.md. Finished passes (plugins14 … plugins43): `git log -p -- research/plugins-handover.md`.

Work comes from `task port:queue` (callees first, `--ready`); ai, vehicles, electricity first. Hunt only for a
merge-blocking regression. Branch each fix from origin/master, keep branches big, land in batched merge waves.
Measure with `porttags progress --merges`.

## Start here

The hook port has no known missing hook in the soak: every remaining count gap below is NPC movement, boat
physics or PhysX contact fidelity (other lines). Plugins work now = the small trigger kinds (queue 2) and
re-measuring after those lines land.

## Tools

- Scripts (paths inside are out/plugins43's): `out/plugins43/build.sh [host|hostonly]`, `bins.sh` (locked),
  `test.sh [quick]` (locked), `build-counts.sh` (rebuild after any RsfHost change: the soak's default host is
  host-counts), `soak-counts.sh <tag> [host] [bindir]` (env `TRUTH`, `PLUGINS`, `SECS`, `SIM`,
  `RSF_SOAK_SERVER_ARGS`), `cmp.sh <tags>` (vs `REFS`, default run7 run8; `EXTRA=` more hooks), `gaps.sh <tag> [n]`,
  `rt-boot.sh` (ours on 2000/2026, spawn log), `vdecode.py` (probe hex floats), `drops.py` (Item.Drop positions).
- Vanilla reference: `RUN=out/oxide-ref/runN RSF_HOOK_DEPTH=6 RSF_HOOK_CALLERS=a,b RSF_PROBES=<toml>
  tools/locked.sh vanilla tools/oxide-ref/soak.sh`; callers in `hook-counts.tsv.detail`, probes in
  `runN/tap/probe.jsonl` (floats as `"0x…"` bit strings).
- References: run7 (fixed patcher), run8 (`ref8.sh`, probes-drop.toml), run9 (`ref9.sh`, callers + Item.MaxStackable).
  Refs run1–6 are stale for any hook a bot's demolish or rejoin touches: compare against run7+.
- Ours' callers: `RSF_HOOK_CALLERS`; zone hooks `RUST_LOG=rsf_server::plugins::zone_hooks=debug`.

## Live queue

1. When the PhysX line lands body-static touches, call `stack_hooks::world_item_collided` from them too
   (vanilla's OnCollision fires for statics with hitEntity null). That closes most of OnMaxStackable
   (vanilla 2857 vs ours 1441; DroppedItem.OnCollision 1237 vs 151).
2. Small trigger kinds for OnEntityEnter (1–4 each, need `--host`): TriggerParent × DroppedItem,
   TriggerParentEnclosed, TriggerEnsnare, TinCanAlarm detection. Not ported: TriggerNoRespawnZone, horses'
   TriggerHurtNotChild/PlayerForce.
3. OnEntityKill ProjectileWeaponMod/BaseProjectile ~3× and BaseLauncher 19/0 on ours (OnEntitySpawned too): bot
   gives differ per run; check with `RSF_HOOK_CALLERS` before calling it a gap.
4. OnPlayerKicked: run5 had 15 StartSleeping from BasePlayer.Kick (a plugin kicks bots on vanilla); since the
   patcher fix run7 has 1 (vanilla NRE in Server_RemoveSavedNumber, which ours now matches). Re-check with run7+.
5. Older, unverified: lockstep with plugins 4–30× slower than wall; restored NPCs have no capsule.

Other lines own: OnEntityEnter TargetDetection × vendors (turret targeting), rhib scientists + radiation/NoRespawn
zones (boats never move: no boat body), heatSource/radiation × dwellers and scarecrows (NPC movement);
BoatAI.EnsureHasFuel → AddFuel (183 MaxStackable, boats again).

## Gotchas

- A RsfHost or stand-in (`Impl/ServerInfo.cs`) change needs `--host` and, at merge, `task standin plugins:build`
  from the merged tree before the plugin test.
- Hooks fired inside a routed body run on the sim thread: `PluginHost::lent` is set per `frame`, not at boot.
- Patcher: box literal hook args with `TypeSystem.Boolean`, never `Import(typeof(bool))` (resolves to the
  patcher's .NET 10 CoreLib → TypeLoadException kicks).
- Plugins never make outbound HTTP: the webrequest API is intercepted, logged and failed.
