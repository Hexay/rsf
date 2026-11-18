# Oxide plugin host: handover (2026-11-18, fix-plugins29, plugins31 pass)

Branch `fix-plugins29` (from fix-plugins28 46609b68; origin/master 05117df1 merged, batch 12 not
yet landed), worktree `/srv/agents/work/rf-plugins5`. ABI **17** (hooks are name-mapped). Changed
both sides, so the merge needs a stand-in **and** host rebuild (`task plugins:build`) from the
merged tree before the plugin test:
- Stand-in: `Standin/Impl/Routed.cs` adds `Bootstrap.StartupShared` (routed site).
- RsfHost: new `CombatHooks.cs`; `ContainerSync` mirrors `LootableCorpse.containers`, asked by
  `net id | (slot + 1) << 56` (a host without it never asks; a server without it answers none).
Branch builds: stand-in `out/plugins31/standin`, host `out/plugins31/host`. Truth: no installs.
Pushed ungated; checks (`out/plugins31/test.sh`): plugins server test, gate clippy set
`--profile sim -D warnings`, `cargo test -p rsf-plugins -p rsf-deploy`, porttags lint.

## Done in this pass

- Goal 0: filtered regress of plugins30's paths (turrets, quarry, keycard, corpses, landing,
  condition loss, item move/stack/wear; 25 entries, `out/plugins31/regress0.log`): 25 PASS.
  This pass's paths (fire, drink, NPC corpses, ticks, ovens, heli, research; 16 entries,
  `regress1.log`): 16 PASS.
- Hooks at vanilla points (PLUGINS-HOOKS.md rows after OnPlayerLand):
  - OnWeaponFired (7 subscribers): CLProject after the projectile loop; ProjectileShoot = the
    RPC's bytes (`ProjectileShoot.Deserialize`), ItemModProjectile = the ammo def's.
  - OnCorpsePopulate (4): NPCPlayer.CreateCorpse after spawn. Subscribed, ApplyLoot runs after the
    hook on the spawned corpse (uid order differs only then); a BaseCorpse return skips it; the
    plugin's container edits apply at once. Gen2 StartRagdoll site not wired.
  - OnPlayerTick (2): after the input flip (`wasPlayerStalled` false: no stall tracking).
    OnPlayerInput moved after the receiving-snapshot check (vanilla's index 28).
  - OnFindBurnable (2, `OvenEnv::on_find_burnable`), OnPlayerDrink, CanResearchItem,
    OnPatrolHelicopterTakeDamage, OnCrateSpawned (heli + bradley), OnHelicopterDropCrate.
- Harmony: `Bootstrap.StartupShared()` routed (Query, 6 patching mods), replayed at plugin boot
  before Load/OpenConnection. Every other target patched by ≥2 mods was already routed.
- Audit (`out/plugins31/audit.sh`): subscribed and fired 205 → 214 of 352; unfired
  subscriptions 246 → 226.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins30 final (9270cfbb) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins31 final (fadd5dbf, `out/plugins31/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- The run printed LightsOn and LoadingMessages as `crash` (timeouts under scope load); rerun alone
  (`out/plugins31/crash2`) they are compile / ok, their plugins30 rows. Counts above are corrected.
- 78-plugin soak (port 29730): 4 errors, the baseline set. 0 stand-in hits.

## Next

- Not done, with the reason:
  - OnEntityEnter (8): as before (trigger refusal tracking, host trigger components).
  - OnItemSplit (4): the split sites run on world-less `Containers` (move_item's gated body,
    drop, take, vending); needs plumbing a callback through them plus write-back of the source.
  - OnMaxStackable (3): many non-gated callers (partial coverage → disagreeing limits).
  - CanNetworkTo (4): `should_network_to` takes `&World` at 8 sites.
  - OnEventTrigger, OnClanDisbanded, OnEntityReskin, OnTurretToggle/OnInputUpdate (rsf-io has
    no plugin callback), CanPurchaseItem (needs the purchased Item), OnTechTreeNodeUnlock (needs
    TechTreeData nodes), OnItemResearched (scrap exchange not ported).
  - No port: OnNpcTarget, OnMapMarkerAdded, OnSamSiteTarget, OnExcavatorGather,
    OnNpcConversationEnded, OnEntitySaved.
  - Harmony: BetterLoot's livestock patches read private timers (no field mirror);
    ServerMgr.UpdateServerInformation (GatherManager) has no sim-side call (A2S lives on the
    net thread); BasePlayer.OnAttacked (Auxide) needs a HitInfo route.
- Older notes: `git show 46609b68:research/plugins-handover.md`.

## Tools

- `out/plugins31/build.sh [host|hostonly]` (stand-in + host + testmods [+ sim + plugin-load]),
  `bins.sh` (frozen bins + host), `test.sh [quick]`, `verify.sh <tag> <host> <bindir>`,
  `audit.sh`; `out/plugins28/opj.py <Hook>...`.
