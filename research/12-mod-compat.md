# 12 — Oxide plugin and HarmonyMod compatibility: how big is it?

Measured 2026-11-12 against build 26139947 with `tools/modscan` (Roslyn, C#). Inputs and raw output live in
`out/modscan/` (never committed): `tools/modscan/fetch.sh` fetches them, `task modscan` regenerates
`out/modscan/usage.json` (per-mod data + summary) and `out/modscan/tables.md` (every ranked table, longer than
the excerpts here). Ranked usage, proxy risk counts and the Harmony tables: research/12-mod-compat-usage.md.
The host this sized is built (docs/server/PLUGINS.md); the 2026-11-12 effort estimate and recommended order
are in git history.

## Bottom line

- **The top 50 umod plugins touch 3,146 distinct game items** (784 types, 2,456 members; 2,190 once enum values
  and constants are dropped), **358 Unity items** and **390 Oxide items**. That is ~13% of Assembly-CSharp's
  ~5,800 types and ~2.4% of its ~38,800 methods. The surface is large but bounded and measurable.
- **Coverage curve (game members with behaviour): 421 → 50% of plugins, 916 → 80%, 1,675 → 95%, 2,190 → 100%.**
  Half the plugins are small; the last 10% (RaidableBases, CopyPaste, DangerousTreasures, TruePVE, BetterLoot)
  each drag in hundreds of members.
- **Oxide itself is MIT-licensed and Oxide.Core targets netstandard2.0.** The "reimplement Oxide" layer is mostly
  *host Oxide.Core on CoreCLR*. The real work is the game proxies and the Unity shim.
- **Fields dominate the game API:** 11,776 field references vs 6,683 method calls. 38/50 plugins write game
  fields (1,256 sites, 439 distinct fields). Because plugins are compiled from source, the stand-in can expose
  those fields as properties. Only 5 ref/out field uses (4 plugins) break that.
- **35/50 plugins don't compile against vanilla Assembly-CSharp** (CS0122). They use members that Oxide's
  patcher makes public (1,519 modifiers in `Rust.opj`). The stand-in has to be all-public.
- **Reflection on game internals is rare in plugins:** 9/50 use reflection at all, 1 on game types
  (BetterLoot), 1 uses `BindingFlags.NonPublic`. HarmonyMods are the opposite: `AccessTools.*`, `FieldRef` and
  `NonPublic` are routine.
- **Harmony: 72% of the 60 patching mods use only prefix/postfix (80% of vanilla HarmonyMods), and 84% of all
  299 patches are prefix/postfix.** Transpilers appear in 16 mods (27%), concentrated in older Harmony-1
  Oxide-hosted plugins (11/32). Patch targets are a flat long tail: 163 distinct methods, and the most-patched
  one (`Bootstrap.StartupShared`) appears in only 6 mods.
- **Effort to "80% of the top 50 drop-in": roughly 27–40 engineer-weeks, or 31–47 with Harmony routing.** The
  gate is gameplay ports more than interop (estimate in git history).

## Method

- **Plugins.** The top 50 Rust plugins on umod.org by downloads (search API, `sort=downloads`, `.cs` downloads
  only), 186,814 non-blank lines in total, median 1,258 lines per plugin. List and download counts:
  `out/modscan/top50.tsv`. GatherManager has 746k downloads and PathFinding 106k.
- **Harmony sample, 66 mods in two groups.**
  - *vanilla* (29): real `HarmonyMods/` DLL projects. Sources: Facepunch's own GatherManager example,
    RustServerMetrics, NoSteam, ZeroPopFPSLimit, HarmonyCustomGenerator, Harmony.Loot, OpenNexus, Ipv4Only,
    Auxide, plus 20 small single-purpose mods from Grimm530/HarmonyMods (only those with ≤3 source files, so
    one author doesn't dominate).
  - *oxidehosted* (37): Eoin-McCartan/Rust.HarmonyMods, Oxide plugins that apply Harmony 1 patches.
  - Codefling's free mods need a login to download, so they weren't sampled. "Popular" can't be measured for
    Harmony mods (no download counts), so treat this group as a sample, not a top-N.
- **Resolution.** Each plugin file, and each Harmony mod directory, is compiled on its own with Roslyn against
  the server's real `RustDedicated_Data/Managed/*.dll` plus Oxide 2.0.7900's DLLs.
  - Oxide.References' bundled Newtonsoft replaces the server's copy.
  - Imports use `MetadataImportOptions.All`, so private members still bind as candidates. Inaccessible members
    are counted, not lost.
- **What gets recorded.** Every bound type/member outside the mod's own source, layered by assembly:
  - *game* = Assembly-CSharp, Facepunch.\*, Rust.\*
  - *unity* = UnityEngine.\*, Unity.\*
  - *oxide* = Oxide.\*
  - *bcl* = System/mscorlib
  - *lib* = Newtonsoft and other libraries

  Overloads collapse to one item per method name. A member is counted under its *declaring* type, so
  `player.transform` is `UnityEngine.Component::transform`.
- **Writes:** assignment, compound assignment, ++/-- and ref/out on fields and properties.
- **Reflection:** calls into `System.Type`, `System.Reflection.*`, `Activator`, `Delegate`, and Harmony's
  `AccessTools`/`Traverse`, with the `typeof(X)` and string-literal target when one is present.
- **Hooks.**
  - The catalog is every `HookName` in Oxide.Rust's `Rust.opj` (740 names at 853 sites), plus hooks Oxide's
    own DLLs raise (Cecil scan for `ldstr` before `Call*Hook*`).
  - Three framework hooks raised through indirection (Init, Loaded, OnFrame) are listed explicitly.
  - A plugin implements a hook when its Plugin subclass declares a method with that name, or has `[HookMethod]`.
- **Harmony patches.**
  - `[HarmonyPatch]` classes are matched on syntax, so Harmony 1 sources resolve too.
  - Manual `harmony.Patch(original, prefix:, …)` calls are resolved through `AccessTools.Method` /
    `typeof(T).GetMethod`.
  - Table-driven `Patch(definition.TargetMethod, …)` calls count the mod's unattributed `Prefix`/`Postfix`
    methods as `<data-driven>` patches.
  - `TargetMethod()` classes count as `<TargetMethod>`.
- **Coverage curve.** Greedy set union: repeatedly admit the plugin that needs the fewest items not yet
  implemented. A plugin is covered only when *every* item it uses in that layer is implemented. Greedy gives an
  upper bound on the true minimum, which is good enough here.
- **Caveats.**
  - 38/50 plugins have compile errors against vanilla. In order of frequency: CS0122 (Oxide-publicized
    members, 35 plugins), CS1061 (members Oxide adds, e.g. `BasePlayer.IPlayer`, or that drifted between
    builds, 17 plugins), and a few overload mismatches.
  - Bindings that fail outright (CS1061) are missing from the counts. The counts are therefore a slight
    undercount.

## Coverage curve

Items needed to fully cover N of the 50 plugins (the number in parentheses is N):

| set | total | 50% (25) | 80% (40) | 95% (48) | 100% (50) |
|---|---|---|---|---|---|
| game items (types + members) | 3,146 | 605 | 1,377 | 2,464 | 3,146 |
| game members | 2,456 | 470 | 1,032 | 1,903 | 2,456 |
| game members with behaviour (no enum values/consts) | 2,190 | 421 | 916 | 1,675 | 2,190 |
| game types | 784 | 157 | 364 | 647 | 784 |
| Unity items | 358 | 65 | 174 | 283 | 358 |
| Oxide items | 390 | 129 | 236 | 312 | 390 |
| hooks implemented | 345 | 49 | 123 | 279 | 345 |
| game + Unity + Oxide items | 3,894 | 905 | 1,942 | 3,143 | 3,894 |

Greedy admission order (game items) is a sensible implementation order:

1. NoGiveNotices, Waypoints, Spawns, PathFinding, Welcomer, AdminPanel, InstantCraft, BuildingActions, InfoPanel,
   TimeOfDay, StackSizeController, GatherManager, AutoDoors, BlueprintManager, BlueprintShare, AdminHammer,
   SignArtist, AutomatedEvents, BGrade, BuildingGrades, ServerRewards, ZLevelsRemastered, ImageLibrary,
   QuickSmelt, FurnaceSplitter (50%).
2. Then ChestStackMultiplier … Vanish, ZoneManager, HumanNPC, AdminRadar (80%).
3. Then XPerience, Backpacks, VehicleLicence, NTeleportation, BetterLoot, TruePVE, DangerousTreasures,
   RaidableBases, CopyPaste.

The median plugin uses 85 game items. RaidableBases alone uses 1,211.

## Risks

- **Boundary performance.**
  - Every proxy member access is a Rust call: 9,113 `BasePlayer` references across the 50 plugins, and 14
    plugins walk `BaseNetworkable.serverEntities`. Per-call cost is small (function pointer, no marshalling of
    blittable ids). The real costs are proxy allocation and lookup, and Oxide's `object[]`-boxing `CallHook` on
    hot hooks (`OnEntityTakeDamage`).
  - Mitigations: a stable proxy cache keyed by net id, the subscription bitset (no crossing when nobody
    listens), and batching only where a hook is per-tick.
  - A CoreCLR GC pause runs on the sim thread, so measure it with the biggest plugins loaded.
- **Field-write sync.**
  - Writes must land in the ECS immediately and mark nothing that vanilla wouldn't. Vanilla needs an explicit
    `SendNetworkUpdate` (17 plugins call `SendNetworkUpdateImmediate`), so the proxy must not auto-send.
  - Writes to shared definitions (`ItemBlueprint`, `ItemDefinition`) require our data to be mutable at runtime.
  - Precompiled HarmonyMods need IL rewriting for field access.
  - ref/out and in-place struct mutation are the only source-level breaks; ref/out is measured (4 plugins),
    struct mutation is not.
- **Determinism.** Plugins add non-replayable behaviour to the sim thread, so replay, regress and gate runs must
  stay plugin-free.
- **API drift.** Plugins track the current Facepunch API (CS1061 drift is already visible on 17 plugins against
  26139947). The stand-in is generated per build, like other build-pinned outputs.
- **Licensing (note only, no conclusions).**
  - Oxide.Core/Rust/CSharp/Unity/Common and Harmony are MIT; reuse carries a notice requirement.
  - The stand-in mirrors Facepunch's and Unity's API surface (names and signatures). Generating it at install
    time from the user's own assemblies, as the project does for other extracted data, avoids shipping it, but
    whether reimplementing an API surface is permitted is an open legal question.
  - Unity's C# reference source is published under a reference-only licence, so the shim must be written from
    documentation, not copied.
  - umod plugin licences vary per plugin; we only read them, and nothing third-party is committed.
