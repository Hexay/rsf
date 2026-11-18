# Oxide plugin host: handover (2026-11-18, fix-plugins33, plugins35 pass)

Branch `fix-plugins33` (from fix-plugins32 18fe3c12, plus origin/master b541fd59, batch 17),
worktree `/srv/agents/work/rf-plugins5`. **ABI 18, unchanged.** The stand-in and the host both
changed, so the merge needs `task plugins:build` from the merged tree before the plugin test:
- StandinGen: copies the game's Managed BCL (mscorlib, netstandard, System*) to `<standin>/monobcl/`.
- RsfHost.csproj: copies `monobcl/` into the host. `PlayerHooks.cs` (OnInventoryNetworkUpdate),
  `ItemHooks.cs` (OnContainerDropItems).
- Oxide.CSharp: `MonoSurface.cs` (new), `RoslynCompiler.cs` (C# 11, Mono-shaped framework refs).
Branch builds: `out/plugins35/standin`, `out/plugins35/host`. Truth: no installs.
Pushed ungated. Checks (`out/plugins35/test.sh`): plugins server test, gate clippy set, rsf-plugins /
rsf-deploy tests, porttags lint. All pass.

## Done in this pass

- Goal 1: MonumentAddons' CS0121. Measured with a Roslyn probe: the language version made no
  difference, and the reference surface did. Plugins now compile against the running .NET with
  every public member of a BCL type that Mono's copy lacks hidden (`MonoSurface`, Cecil, about 3 s
  once per process). MonumentAddons' CS0121 is gone. It still fails on vanilla API drift
  (NetworkableId, FileStorage.Type), as vanilla would.
  - Hiding members dropped .NET 10's `Enumerable.Reverse(T[])`, and BoxLooters then failed: CS0023,
    because C# 14 first-class spans bind `array.Reverse()` to the void `MemoryExtensions.Reverse(Span)`.
    Released Oxide.Compiler (GitHub master) is Roslyn 4.5, so Oxide's "Preview" is C# 11 there. Ours
    is now C# 11 too. Its develop branch is Roslyn 5.0; if that ships, revisit.
  - Load statuses are identical to plugins34 for all 498 plugins.
- Goal 2: 17 degraded and 10 failed, classified. None are ours.
  - Missing dependency, not in the corpus or failing vanilla compile: BetterChatMentions,
    BetterHealth, ClanTeam, PoundBotRaidAlerts, SkipNightUI (ImageLibrary), DiscordDeath/Wipe
    (PlaceholderAPI), MagicEconomicsPanel and Unwound (Economics), BuildingSkins (ImageLibrary;
    `UnloadPlugin(Title)` unloads nothing, then OnPlayerConnected NREs), StatisticsDB
    (PlayerDatabase null in LoadData).
  - Oxide.Ext.Discord not installed: DiscordStatus, DiscordTeam.
  - Oxide's own filename rule: RustIOClans, RustIOFriendlyFire.
  - Plugin config or first-run notices: AnimalHome, ExtendedRecycler, Metabolism, StorageBlocker,
    TimedEvents, Unlootable (LoadDefaultConfig prints "corrupt"), CustomAutoKits (default kit
    name), Voter (API key).
  - Load order, same in Oxide's loader: SurveyMySpot (ZoneManager loads after it),
    CustomSpawnPoints (OnPluginLoaded(Spawns) before its OnServerInitialized sets configData).
  - HTTP refused, by policy: Welcomer, PluginUpdateNotifications.
  - These are from code paths. The load check prints no stack (RSF_PLUGIN_FIRST_CHANCE gave none
    there).
- Goal 3: hooks, next by subscriber count among ported sites. Audit 221 → 224 of 352; unfired
  subscriptions 200 → 193.
  - OnInventoryNetworkUpdate (3): fires per SendUpdatedInventoryInternal (main: LocalPlayer, belt:
    Everyone, wear: LocalPlayer then EveryoneButLocal). The plugin's edit of the proto goes out:
    `Args::buffer` is writable in place, with capacity in `value2` and the length back in
    `bytes_len`. That needed no layout change. The host re-serializes only if the proto changed;
    the spare is 64 KiB.
  - OnContainerDropItems (2): `loot::on_died` before the take. Edits apply at once; non-null leaves
    the items to `on_destroy`.
  - OnBradleyApcInitialize (2): `events::bradley::server_init`; non-null leaves the destinations
    at zero.
  - Test: `tests/plugins/loot.rs` `drop_and_net`.
- Goal 4: the soak's 4 baseline errors are all plugin-side. StackSizeController Unload NRE:
  `_vanillaDefaults` stays null because its GitHub download is refused (policy). Kits and
  ServerRewards warn that PlayerDLCAPI is absent (it is not in the corpus). ServerRewards warns that
  ImageLibrary is absent (vanilla drift compile failure). Not checked on a vanilla+Oxide server:
  none is set up.
- Filtered regress (`out/plugins35/regress1.log`): 8/8 PASS. Entries: inv2-sash-s28,
  inv5-takelock-s7, inv3-lifestory-s14, inventory-openlootpanel, clocks3-loot-s30, hackcrate-loot,
  held-loot-s39, building-demolish-s1.

## Results

| run | ok | loaded | degraded | failed | compile | crash |
|---|---|---|---|---|---|---|
| plugins34 final (`out/plugins34/final2`) | 373 | 390 | 17 | 10 | 98 | 0 |
| plugins35 final (`out/plugins35/final`) | 373 | 390 | 17 | 10 | 98 | 0 |

- Soak: 4 errors (the baseline set), 0 stand-in hits.

## Next

- OnInputUpdate (2): IOEntity.UpdateFromInput lives in rsf-io (engine-free). It needs a gate
  callback into `Io`, and subclass overrides that skip base do not fire it.
- CanPurchaseItem (2): see `git show 18fe3c12:research/plugins-handover.md` § Next.
- OnBonusItemDrop (3): LootContainer.DropBonusItems (scrap yield modifier) is unported.
- Proxy field writes from OnBradleyApcInitialize (BradleyControl's health/speed/range) are not
  mirrored back.
- No port: OnNpcTarget, OnEntitySaved, OnMapMarkerAdded, OnExcavator*, OnSamSiteTarget,
  OnFishCatch, OnItemRepair, OnLootItem, CanSeeStash, clan hooks.
- Older notes: `git show 18fe3c12:research/plugins-handover.md`.

## Tools

- `out/plugins35/build.sh [host|hostonly]` (rebuilds StandinGen too), `bins.sh`, `test.sh [quick]`,
  `verify.sh <tag> <host> <bindir>`, `audit.sh`; `out/plugins28/opj.py <Hook>...`.
- The plugin test's Oxide log: `/tmp/rsf-server-plugins-<pid>/oxide/logs/`.
- ilspycmd needs `DOTNET_ROLL_FORWARD=Major`.
