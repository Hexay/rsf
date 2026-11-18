# Oxide plugin host: handover (2026-11-18, fix-plugins28, plugins30 pass)

Branch `fix-plugins28` (from fix-plugins27 80827a2a; origin/master 05117df1 = batch 11 merged in),
worktree `/srv/agents/work/rf-plugins5`. ABI **17** (unchanged: hooks are name-mapped). RsfHost
changed (ItemHooks, EntityHooks, new DeviceHooks): the shared host needs `task plugins:build` from
the merged tree before the merge's plugin test. Stand-in unchanged. Truth: no new installs. Branch
host `out/plugins30/host` (stand-in `out/plugins28/standin`); `RSF_PLUGIN_TRUTH=out/plugins24/truth`.
Pushed ungated; checks run (`out/plugins30/test.sh`): plugins server test, gate clippy set
`--profile sim -D warnings`, `cargo test -p rsf-plugins -p rsf-deploy`, porttags lint; clippy
(rsf-server, rsf-plugins) again after the master merge.

## Done in this pass

- The 98 compile rows, classified: all are plugin-side. Each failing plugin was compiled against
  vanilla 26139947's Assembly-CSharp + Oxide refs (`tools/modscan` with `MODSCAN_DIAG=1`, which now
  prints every error with its code). Every stand-in error also occurs against vanilla, except 4
  environment-only messages (net9/10 BCL overloads: `MemoryExtensions.ToLower(span)`,
  `string.Join(params ReadOnlySpan)`, `string?`), and SingletonComponent.OnDestroy's access
  (ZoneManagerTime). Each of those plugins also fails on a vanilla error. The vanilla errors are API
  drift: NetworkableId/ItemId vs uint, ClientRPCPlayer, Pool.GetList/FreeList, BaseEntity.SetFlag
  (gone in this build: SetFlagLocal/StartSetFlags), StringView args, FileStorage signatures,
  PlayerInventory.AllItems, ItemCraftTask.owner, SendNetworkUpdateImmediate(bool). The other 3
  rows (AbsolutGifts, GodmodeIndicator, UiPlus) are "missing dependency ImageLibrary", which is
  itself a compile row. No stand-in gap was found. Redo: link the failing `.cs` files into a
  directory and run modscan on it (`DOTNET_ROLL_FORWARD=Major`: only .NET 10 is installed).
- Degraded/failed rows (17/10): the same rows as plugins29, all plugin-side (see
  `git show 0111c222:research/plugins-handover.md`; new reasons: CustomAutoKits default config,
  SkipNightUI needs ImageLibrary).
- 13 hooks at their vanilla points (PLUGINS-HOOKS.md rows after the engine rows):
  - CanWearItem: through the move gate (`Gate::wear`, answered before CanAcceptItem), with a `bool`
    replacing the callback (`ItemContainer::can_accept_item_with`).
  - CanStackItem: MoveToContainer's two stack tests (`Gate::stacks`). Other CanStack callers fire
    none.
  - OnLoseCondition: ref amount through `position[0]`, at every LoseCondition site with an owner.
    The host calls OnLoseCondition itself, never Oxide's IOnLoseCondition, which would subtract
    the condition a second time.
  - `plugins/device_hooks.rs`: OnTurretDeauthorize/ClearList/ModeToggle, OnQuarryToggle,
    OnPlayerCorpseSpawned, OnCardSwipe, OnElevatorMove, OnElevatorButtonPress, OnPlayerLand.
  - Test: `tests/plugins/devices.rs`.
- Audit (`out/plugins30/audit.sh`): subscribed and fired 193 → 205 of 352;
  unfired subscriptions 268 → 246.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins29 final2 (1bb47014) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins30 final (9270cfbb, `out/plugins30/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- 78-plugin soak (port 29730): 4 errors, the same as the baseline (StackSizeController Unload NRE
  + 3 missing-partner warnings). 0 stand-in hits, server exit 0.

## Next

- Not done, with the reason:
  - OnEntityEnter (8 plugins): TriggerBase's hook cancels only the `entityContents` add, and
    TriggerParent parents before it. A refusal needs per-collider "refused" tracking, so the hook
    is not re-fired each step, plus host trigger components (TriggerHurtNotChild.SourceEntity).
  - CanNetworkTo: `should_network_to` takes `&World` at 8 sites.
  - OnMaxStackable: MaxStackable is called on many non-gated paths; partial coverage would let
    stack limits disagree between paths.
  - OnItemSplit: a returned Item needs the source's proxy amount written back.
  - OnEventTrigger: truth has no event prefab name.
  - OnClanDisbanded: subscribers expect the Clans plugin's signature.
  - OnEntityReskin: the reskin is not ported.
  - OnTurretToggle: rsf-io has no plugin callback.
  - Still no port: OnNpcTarget, OnWeaponFired, OnMapMarkerAdded, OnSamSiteTarget.
- 1-subscriber hooks with ported sites (`ported.py`-style scan: audit tsv × `port:` tags):
  OnPayForUpgrade, OnTimedExplosiveExplode, OnPatrolHelicopterTakeDamage/Kill, OnWireConnect,
  OnTeamUpdated, OnPlayerDrink, OnHelicopterDropCrate, OnFlameExplosion.
- Older notes: `git show 80827a2a:research/plugins-handover.md`.

## Tools

- `out/plugins30/build.sh [host]` (branch host + testmods, sim server/client, plugin-load),
  `test.sh [quick]`, `verify.sh <tag> <host> <bindir>`, `audit.sh`; `out/plugins29/il.sh`,
  `one.sh`; `out/plugins28/opj.py <Hook>...`.
