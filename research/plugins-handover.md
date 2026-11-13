# Oxide plugin host: handover (2026-11-13, fix-plugins15)

Branch `fix-plugins15` (fix-plugins14 + origin/master 6497b0f8), worktree
`/srv/agents/work/rf-plugins5`.
ABI stays **12**. Stand-in unchanged (out/plugins13/standin). RsfHost changed (`ItemHooks.cs`,
`EntityHooks.cs`): the shared `out/plugins/26139947` needs `task plugins:build` after the merge.
Branch host: `out/plugins15/host`; tests: `out/plugins15/t.sh`; gate with
`RSF_PLUGIN_HOST=…/out/plugins15/host tools/fixgate.sh`.
Truth: nothing new (fix-plugins14's `out/truth-staged/plugins14/blueprints.json` still applies
if not installed).

## Done on fix-plugins15

- Hooks (PLUGINS-HOOKS.md rows, `tests/plugins/items.rs`): OnPlayerViolation
  (`rsf_antihack::Env::on_violation` at AddViolation's start; `add_violation` returns `Option`,
  server env `entity/antihack_hook.rs` lends the world while a plugin listens), OnItemUse
  (`plugins::item_hooks::item_use` at pay/ammo/thrown UseItem; int result = amount),
  OnFuelConsume (`OvenEnv::on_fuel_consume`), OnItemAddedToContainer/RemovedFromContainer
  (`item::container_log` notes Insert/Remove while subscribed, fired in `plugins::frame`).
  Injection points read from Oxide's Rust.opj (InjectionIndex vs `rsre show --il`).
- plugin-load: `// Requires:` with a UTF-8 BOM was never copied (trim keeps U+FEFF); now
  transitive, plus `RSF_PLUGIN_DEPS` dirs.

## Top-200 failures (fix-plugins15 run: 158 load / 151 ok, compile 36, failed 5, crash 1)

Before (fix-plugins14): 156 / 149, compile 34, failed 10, crash 0. DynamicPVP and ZonePerms
now load (ZoneManager pulled in). Every compile failure was checked against the 26139947
decompile: each is a member the build lacks (plugins written for newer/older builds), none a
stand-in gap. Clusters: FileStorage API with NetworkableId/HasFiles/Reassign/GetCrc
(ImageLibrary 2.0.69 and its dependents UiPlus/LustyMap/AbsolutGifts, SignArtist, CopyPaste,
MonumentAddons, Backpacks, TebexPlugin); `BaseEntity.SetFlag` (renamed in 26139947: AutoCode,
BuildingActions, QuickSmelt, VendingManager, WarCopter, WorldShops); `ConsoleSystem.Arg.Args` is
`StringView[]` (Arkan, WarpSystem, WipeAssistant, UpdateNotice); `Pool.FreeList/GetList`
(MagicLoot, NightZombies, WeaponTrajectory); `BasePlayer.ClientRPCPlayer`/`SendFullSnapshot`
(TownTeleport, WarpSystem, WorldShops, EventManager); `string.IsNullOrEmpty` misuse (GUIShop,
ServerArmour, XPerience); removed types (MiniCopter, BaseRidableAnimal, NPCPlayerApex);
singles (ActiveSort ItemId, BaseRepair GetForPosition, CupboardNoDecay authorizedPlayers,
NightVision ToProto(NetWrite), RaidableBases, VehicleVendorOptions, WhoaBoy, WipeBlock, XpRevived).
Failed: ClanTeam (Clans plugin not in the corpus), DiscordStatus/Rustcord (Oxide.Ext.Discord, an
extension DLL), SkipNightUI (needs ImageLibrary), Voter (needs an API key). Crash: AbsolutGifts
now times out (120 s) with its ImageLibrary dependency failing to compile; not looked at.
Environment note: our compile is LanguageVersion.Preview over .NET 9 (`RoslynCompiler.cs`), so
MonumentAddons also hits a C# 13 `string.Join` params-span ambiguity vanilla's Mono refs lack.

## Not done / next

- **Priority: compile loop on a failing `// Requires:` dependency.** AbsolutGifts + ImageLibrary
  (which can't compile on 26139947): Oxide recompiles ImageLibrary endlessly (about 1236 rounds in
  300 s) and plugin-load never reports, so a server running both most likely hangs in plugin boot.
  UiPlus with the same dependency fails fast with "requires missing dependencies". Suspect: our
  in-process `CompilerService`/`RoslynCompiler` leaves the failed requirement in
  `LoadingPlugins`, or a new compilation keeps re-adding it. Fix: a compile failure is final for
  its source until the file changes; its dependents fail as missing; add a host test with a
  dependency that fails to compile. Repro: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500
  RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one
  out/modscan/src/oxide-top200/AbsolutGifts.cs --host out/plugins15/host`.
- CanAcceptItem: `ItemContainer::can_accept_item` runs inside borrowed inventories (moves.rs,
  swap.rs, deposit.rs…); firing it needs those callers to lift the check out of the borrow.
- OnItemUse at container UseItem sites (turret ammo, quarry/coop, vehicle fuel, craft).
- Harmony routes: ResourceDispenser.GiveResourceFromItem / AssignFinishBonus, Chat.sayImpl /
  Broadcast (Route has two strings; Broadcast needs three), BasePlayer.PlayerInit (stash conn +
  identity for the original), SaveRestore.Load / DoAutomatedSave.
- Engine gaps: bone children don't follow a moving parent; containers mirrored for
  StorageContainer only; `LootContainer.PopulateLoot`/`SpawnLoot` throw.
- OWN_REPAIR types' own DoRepair/BuildCost; doors can't be `rsf.spawn`ed alone (need a doorway).
- PlayerGrid staleness after a teleport (voice relay, heli targets): see fix-plugins14's
  handover in git history (`git show a154f436:research/plugins-handover.md`).

## Tools

- One plugin: `RSF_PLUGIN_LOAD_KEEP=1 target/debug/plugin-load --one <file.cs> --host <dir>`.
- Top 200: `RSF_PLUGIN_DEPS=out/modscan/src/oxide-top500 target/debug/plugin-load --host
  out/plugins15/host --plugins out/modscan/src/oxide-top200 --out out/plugins15/load200`.
- A hook's vanilla point: Rust.opj (`out/oxide-src/Oxide.Rust/resources/Rust.opj`,
  InjectionIndex = IL instruction index; ArgumentBehavior 3 = all incl. `this`, 2 = params) and
  `task rsre -- show 26139947 "Type::Method" --il`.
- botfarm repro in a worktree needs `target/sim/libsteam_api.so` (copy it from the cargo build
  dir's `steamworks-sys-*/out`).
