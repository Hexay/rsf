//! A plugin's `Physics.Raycast` / `OverlapSphere` against the server's physics, `NavMesh` without a
//! navmesh, `serverEntities` listing and finding the server's entities, and outbound HTTP failing
//! locally (Oxide webrequest and UnityWebRequest), and a HarmonyMods/ DLL loaded and patching.

use std::path::Path;
use std::time::Duration;

use super::super::harness::Harness;
use super::run;

pub(super) const WORLD: &str = r#"
using System.Collections;
using System.Linq;
using UnityEngine;
using UnityEngine.AI;
using UnityEngine.Networking;

namespace Oxide.Plugins
{
    [Info("RsfWorld", "rsf", "1.0.0")]
    class RsfWorld : RustPlugin
    {
        string http = "";

        [ConsoleCommand("rsf.ray")]
        void Ray(ConsoleSystem.Arg arg)
        {
            var from = new Vector3(arg.GetFloat(0), 900f, arg.GetFloat(1));
            RaycastHit hit;
            if (!Physics.Raycast(from, Vector3.down, out hit, 2000f, arg.GetInt(2))) { arg.ReplyWith("miss"); return; }
            var near = Physics.OverlapSphere(hit.point, 0.5f, arg.GetInt(2));
            var scene = Physics.defaultPhysicsScene.Raycast(from, Vector3.down, 2000f, arg.GetInt(2));
            arg.ReplyWith($"{hit.point.y:R} {hit.distance:R} {hit.GetEntity()?.net.ID.Value ?? 0} {hit.collider is TerrainCollider} {near.Length > 0} {scene}");
        }

        [ConsoleCommand("rsf.nav")]
        void Nav(ConsoleSystem.Arg arg)
        {
            NavMeshHit hit;
            arg.ReplyWith(NavMesh.SamplePosition(Vector3.zero, out hit, 20f, NavMesh.AllAreas).ToString());
        }

        [ConsoleCommand("rsf.realm")]
        void Realm(ConsoleSystem.Arg arg)
        {
            var id = new NetworkableId(ulong.Parse(arg.GetString(0)));
            var found = BaseNetworkable.serverEntities.Find(id);
            var listed = BaseNetworkable.serverEntities.OfType<BaseEntity>().Any(e => e.net.ID == id);
            arg.ReplyWith($"{BaseNetworkable.serverEntities.Count > 0} {found?.net.ID == id} {listed}");
        }

        [ConsoleCommand("rsf.spawn")]
        void SpawnOne(ConsoleSystem.Arg arg)
        {
            var e = GameManager.server.CreateEntity("assets/bundled/prefabs/autospawn/resource/loot/loot-barrel-1.prefab", new Vector3(arg.GetFloat(0), 10f, 0f));
            e.Spawn();
            arg.ReplyWith($"{e.net?.ID.Value ?? 0} {e is LootContainer} {BaseNetworkable.serverEntities.Find(e.net.ID) == e}");
        }

        [ConsoleCommand("rsf.http")]
        void Http(ConsoleSystem.Arg arg)
        {
            if (arg.GetString(0) == "send")
            {
                webrequest.Enqueue("https://example.invalid/x", null, (code, body) => http += $"oxide {code} {body.Length};", this);
                ServerMgr.Instance.StartCoroutine(Unity());
            }
            arg.ReplyWith(http);
        }

        [ConsoleCommand("rsf.harmonymods")]
        void HarmonyMods(ConsoleSystem.Arg arg)
        {
            var mods = string.Join(",", HarmonyLoader.GetHarmonyMods().Select(m => m.Name));
            // Reflection enters the method itself, so the mod's detour runs even where the JIT would inline.
            var suicide = typeof(BasePlayer).GetMethod("CanSuicide").Invoke(BasePlayer.activePlayerList[0], null);
            arg.ReplyWith($"{mods} {suicide}");
        }

        IEnumerator Unity()
        {
            var www = UnityWebRequest.Get("https://example.invalid/y");
            yield return www.SendWebRequest();
            http += $"unity {www.result} {www.responseCode};";
        }
    }
}
"#;

pub(super) fn physics(h: &mut Harness) {
    let mask = 1 << 23 | 1 << 16 | 1 << 21;
    let (x, z) = (3.0, 4.0);
    // The harness has no terrain collider: a flat one, so the ray has something to hit.
    let phys = crate::physics::Physics::terrain_only(1000, vec![20_000; 16], Default::default());
    h.sim.world_mut().insert_resource(phys.clone());
    let filter = rsf_physics::QueryFilter::mask(mask);
    let ours = phys.world.raycast(rsf_physics::v3(x, 900.0, z), rsf_physics::v3(0.0, -1.0, 0.0), 2000.0, &filter);
    let reply = run(h, &format!("rsf.ray {x} {z} {mask}")).unwrap_or_default();
    match ours {
        None => panic!("the terrain ray missed"),
        Some(hit) => {
            let terrain = hit.collider == rsf_physics::ColliderRef::Terrain;
            let p: Vec<&str> = reply.split(' ').collect();
            let f = |i: usize| p.get(i).and_then(|s| s.parse::<f32>().ok());
            assert_eq!((f(0), f(1)), (Some(hit.point.y), Some(hit.distance)), "Physics.Raycast = the server's ray: {reply}");
            let rest = format!("{} {} True True", hit.owner, if terrain { "True" } else { "False" });
            assert_eq!(p[2..].join(" "), rest, "entity, collider type, overlap, PhysicsScene ray: {reply}");
        }
    }
    assert_eq!(run(h, "rsf.nav").as_deref(), Some("False"), "no navmesh: no sample");
}

pub(super) fn realm(h: &mut Harness, id: u64) {
    assert_eq!(run(h, &format!("rsf.realm {id}")).as_deref(), Some("True True True"), "serverEntities lists and finds it");
}

/// `CreateEntity` + `Spawn`: the server spawns the barrel now, and the proxy is that entity's.
pub(super) fn spawn(h: &mut Harness) {
    let reply = run(h, "rsf.spawn 34").unwrap_or_default();
    let (id, rest) = reply.split_once(' ').unwrap_or_default();
    assert_eq!(rest, "True True", "{reply}");
    let e = super::entity(h, id.parse().unwrap()).expect("spawned on the server");
    let w = h.sim.world();
    assert_eq!(w.get::<crate::entity::Networkable>(e).unwrap().prefab_id, crate::testing::synthetic::BARREL);
    assert_eq!(w.get::<crate::entity::Transform>(e).unwrap().position.x, 34.0);
}

/// `task plugins:build`'s sample HarmonyMod into `<server>/HarmonyMods`, next to the Oxide root.
pub(super) fn install_harmony_mod(host: &Path, oxide: &Path) -> Result<(), String> {
    let mods = oxide.parent().ok_or("oxide root has no parent")?.join("HarmonyMods");
    std::fs::create_dir_all(&mods).map_err(|e| e.to_string())?;
    let dll = host.join("testmods/RsfHarmonyMod.dll");
    std::fs::copy(&dll, mods.join("RsfHarmonyMod.dll")).map(drop).map_err(|e| format!("{}: {e}", dll.display()))
}

/// Vanilla's HarmonyLoader loaded it at boot: listed, and its `CanSuicide` prefix answers.
pub(super) fn harmony_mod(h: &mut Harness) {
    assert_eq!(run(h, "rsf.harmonymods").as_deref(), Some("RsfHarmonyMod False"));
    // Vanilla's harmony.unload / harmony.load (ConVar.Harmony): unpatched, then loaded again.
    run(h, "harmony.unload RsfHarmonyMod");
    let unloaded = run(h, "rsf.harmonymods").unwrap_or_default();
    assert!(!unloaded.contains("RsfHarmonyMod") && !unloaded.ends_with("False"), "{unloaded}");
    run(h, "harmony.load RsfHarmonyMod");
    assert_eq!(run(h, "rsf.harmonymods").as_deref(), Some("RsfHarmonyMod False"));
}

pub(super) fn outbound(h: &mut Harness) {
    // Oxide logs the refusal from its request thread, so that line may land in this capture.
    let sync = run(h, "rsf.http send").unwrap_or_default();
    assert!(!sync.contains("oxide ") && !sync.contains("unity "), "nothing completes synchronously: {sync}");
    // Oxide's completion comes through its web request thread: a few frames, more under load.
    let mut got = String::new();
    for _ in 0..100 {
        h.advance(Duration::from_millis(50));
        got = run(h, "rsf.http").unwrap_or_default();
        if got.contains("oxide 0 0;") {
            break;
        }
    }
    assert!(got.contains("oxide 0 0;") && got.contains("unity ConnectionError 0;"), "both fail locally: {got}");
}
