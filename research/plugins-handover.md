# Oxide plugin host: handover (2026-11-12)

Branch `fix-plugins2`, worktree `/srv/agents/work/rf-plugins2`. How it works:
`docs/server/PLUGINS.md`. Oxide recon (boot sequence, hook dispatch, subscription storage):
`research/plugins-oxide-recon.md`.

## State

- Oxide 2.0.7900 boots in-process. The fix for the old SIGSEGV is `rsf-plugins/src/altstack.rs`.
- Wired:
  - console (`IOnServerCommand` + the command index);
  - chat (`IOnPlayerChat`, `/` commands);
  - `IOnPlayerConnected` / `OnPlayerDisconnected`;
  - `OnServerSave`;
  - frames and timers;
  - shutdown.
- The tests pass: `rsf-plugins/tests/host.rs`, and `rsf-server` `tests::plugins` (NoGiveNotices +
  BGrade + a timer plugin).
- Top 50: run `task modscan:load`, then read `out/modscan/load.md`. That report holds the current
  load count and the ranked blockers.

## Next

1. Entity/item proxies. Most remaining blockers are Unity-side:
   - `Component.GetComponent`, `SingletonComponent<T>.Instance`, `GameObject..ctor`, `TOD_Sky.Instance`;
   - `Object.FindObjectsOfType`, `Resources.FindObjectsOfTypeAll`;
   - `ItemContainer..ctor`, `Effect..ctor`, `Rust.DamageTypeList..ctor`;
   - `BasePlayer.PersistantPlayerInfo`, `GameManifest.Current`.

   This is research/12-mod-compat.md § Recommended order 3–4.
2. Constructors of non-Unity data types throw. They should run as plain constructors.
   `DamageTypeList` and `Effect` show this.
3. The StandinGen data-type changes:
   - Static field initializers are not emitted, so the fields default.
   - Fields of Unity-object types are throwing properties. This breaks `out player.serverClan`
     (TruePVE CS0206).
4. Assemblies plugins reference: `System.Drawing.Common` (CopyPaste, SignArtist),
   `Facepunch.Sqlite` (ImageLibrary), `Oxide.Core.MySql` (XPerience), `UnityEngine.AI.NavMesh`
   (RaidableBases, DangerousTreasures), `UnityWebRequest.SendWebRequest` (BetterLoot).
5. Godmode, SpawnHeli and AdminUtilities throw an NRE in OnServerInitialized. A static field
   initializer is the likely cause (see 3).
6. Phase 2 hook sites: gate each vanilla call point on `rsf_plugins::subscribed(Hook::X)`
   (entity spawn/kill/damage, sleep, respawn), and keep it zero-cost when nothing is subscribed.
