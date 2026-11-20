using System.Collections.Generic;
using System.Linq;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// spawngroups.&lt;size&gt;.&lt;seed&gt;.json (rsf_server falls back to an older dump's spawngroups.json): every <c>SpawnGroup</c> (and subclass), <c>IndividualSpawner</c>,
    /// <c>PuzzleReset</c> and <c>WakeAIZ</c> of the loaded world, with fields, world pose, root (a
    /// monument's prefab path) and root-space pose, each group's spawn points (Awake's array) and
    /// SpawnHandler index; the NPCDwelling prefabs groups spawn, with their own groups in prefab
    /// space; and the NPC prefabs groups spawn. Monument prefabs don't load through FindPrefab
    /// (RadiationDump): run it on the world the data is for (SEED/SIZE, recorded as `seed`/`size`).
    /// </summary>
    internal static class SpawnGroupDump
    {
        public static void SpawnGroups(Out o)
        {
            var ser = new Ser(maxDepth: 2, maxList: 64);
            // SpawnHandler.SpawnGroups (Awake order): SpawnGroupTick walks it one group a frame
            var handler = (System.Collections.IEnumerable)HarmonyLib.AccessTools.Field(typeof(SpawnHandler), "SpawnGroups").GetValue(SingletonComponent<SpawnHandler>.Instance);
            var order = new Dictionary<Object, int>();
            foreach (var x in handler) order[(Object)x] = order.Count;
            var groups = new List<object>();
            foreach (var g in Object.FindObjectsByType<SpawnGroup>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = Pose(ser, g, g.transform);
                rec["$handlerIndex"] = order.TryGetValue(g, out var gi) ? gi : -1;
                // Awake's `spawnPoints` (active children then); a point's GameObject may be off now
                var awake = (BaseSpawnPoint[])HarmonyLib.AccessTools.Field(typeof(SpawnGroup), "spawnPoints").GetValue(g);
                var points = new List<object>();
                foreach (var p in awake ?? g.GetComponentsInChildren<BaseSpawnPoint>(true)) points.Add(Pose(ser, p, p.transform));
                rec["$points"] = points;
                rec["$registered"] = awake != null;
                rec["$population"] = g.currentPopulation;
                groups.Add(rec);
            }
            var individuals = new List<object>();
            foreach (var s in Object.FindObjectsByType<IndividualSpawner>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = Pose(ser, s, s.transform);
                rec["$handlerIndex"] = order.TryGetValue(s, out var si) ? si : -1;
                individuals.Add(rec);
            }
            var puzzles = new List<object>();
            foreach (var r in Object.FindObjectsByType<PuzzleReset>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = Pose(ser, r, r.transform);
                // GetSpawnGroups / GetResetObjects: physics overlaps at the reset, as groups' $path@$position
                rec["$spawnGroups"] = r.GetSpawnGroups().Where(g => g != null).Select(g => Place(g.transform)).ToList();
                rec["$resetObjects"] = r.GetResetObjects().Where(x => x != null).Select(x => Place(x.transform)).ToList();
                var ent = r.GetComponent<BaseEntity>();
                rec["$entity"] = ent == null ? null : ent.GetType().Name;
                rec["$origin"] = r.playerDetectionOrigin == null ? null : ser.Value(r.playerDetectionOrigin.position);
                // DoReset's Vis.Entities centres
                rec["$resetWorld"] = (r.resetPositions ?? new Vector3[0]).Select(p => ser.Value(r.transform.TransformPoint(p))).ToList();
                puzzles.Add(rec);
            }
            // ScientistBoatOilrigManager's spawner (a puzzle reset object, keyed by its $place)
            var boats = new List<object>();
            foreach (var b in Object.FindObjectsByType<BoatGroupSpawner>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = Pose(ser, b, b.transform);
                rec["$place"] = Place(b.transform);
                boats.Add(rec);
            }
            var seen = new HashSet<string>();
            var prefabs = Dwellings(ser, seen);
            var tree = Out.Obj();
            tree["boats"] = boats;
            tree["seed"] = World.Seed;
            tree["size"] = World.Size;
            tree["wakes"] = Wakes(ser);
            tree["npcs"] = Npcs(seen);
            tree["prefabs"] = prefabs;
            tree["groups"] = groups;
            tree["individuals"] = individuals;
            tree["puzzles"] = puzzles;
            tree["noPlayersResets"] = NoPlayersResets(ser);
            tree["dungeons"] = Dungeons(ser);
            o.Write($"spawngroups.{World.Size}.{World.Seed}.json", tree, groups.Count);
        }

        /// <summary>Entity prefabs the groups spawn that carry groups (NPCDwelling's), in prefab space.</summary>
        private static List<object> Dwellings(Ser ser, HashSet<string> seen)
        {
            var prefabs = new List<object>();
            var paths = Object.FindObjectsByType<SpawnGroup>(FindObjectsInactive.Include, FindObjectsSortMode.None)
                .Where(g => g.prefabs != null).SelectMany(g => g.prefabs).Select(e => e?.prefab?.resourcePath).ToList();
            // JunkPile.SpawnInitialCoroutine spawns its `spawngroups` (piles come from spawn populations)
            paths.AddRange(Game.Entities().Where(e => Game.Prefab(e.Key)?.GetComponent<JunkPile>() != null).Select(e => e.Key));
            // ProceduralDynamicDungeon.GenerateGrid instantiates these cells; InitSpawnGroups spawns their groups
            foreach (var e in Game.Entities())
            {
                var pdd = Game.Prefab(e.Key)?.GetComponent<ProceduralDynamicDungeon>();
                if (pdd?.cellPrefabReferences != null) paths.AddRange(pdd.cellPrefabReferences.Select(r => r?.resourcePath));
            }
            foreach (var path in paths)
            {
                if (string.IsNullOrEmpty(path) || !seen.Add(path)) continue;
                var go = Game.Prefab(path);
                if (go == null) continue;
                var inner = new List<object>();
                foreach (var sg in go.GetComponentsInChildren<SpawnGroup>(true))
                {
                    var rec = Local(ser, sg, sg.transform, go.transform);
                    var points = new List<object>();
                    foreach (var p in sg.GetComponentsInChildren<BaseSpawnPoint>()) points.Add(Local(ser, p, p.transform, go.transform));
                    rec["$points"] = points;
                    inner.Add(rec);
                }
                var ent = go.GetComponent<BaseEntity>();
                if (inner.Count == 0 && !(ent is NPCDwelling)) continue;
                var prec = Out.Obj();
                prec["path"] = path;
                prec["$type"] = ent != null ? ent.GetType().Name : "";
                if (ent is NPCDwelling dw)
                {
                    prec["NPCSpawnChance"] = dw.NPCSpawnChance;
                    prec["npcSpawner"] = dw.npcSpawner != null ? VehicleDump.Path(dw.npcSpawner.transform, go.transform) : null;
                    var nested = new List<object>();
                    foreach (var sg in dw.spawnGroups) nested.Add(sg != null ? VehicleDump.Path(sg.transform, go.transform) : null);
                    prec["spawnGroups"] = nested;
                }
                if (ent is JunkPile jp)
                    prec["spawnGroups"] = jp.spawngroups.Select(sg => sg != null ? VehicleDump.Path(sg.transform, go.transform) : null).ToList();
                if (go.GetComponent<ProceduralDungeonCell>() != null)
                {
                    // ProceduralDungeonCell.Awake: spawnGroups = GetComponentsInChildren<SpawnGroup>() (active only)
                    prec["$type"] = "ProceduralDungeonCell";
                    prec["spawnGroups"] = go.GetComponentsInChildren<SpawnGroup>().Select(sg => VehicleDump.Path(sg.transform, go.transform)).ToList();
                }
                prec["groups"] = inner;
                prefabs.Add(prec);
            }
            return prefabs;
        }

        /// <summary>Every NPCPlayer prefab (group, BoatAI or direct spawns): EquipLoadout's Range(0, loadouts.Length), the navmesh requirement.</summary>
        private static SortedDictionary<string, object> Npcs(HashSet<string> seen)
        {
            var npcs = Out.Obj();
            var all = new List<SpawnGroup>(Object.FindObjectsByType<SpawnGroup>(FindObjectsInactive.Include, FindObjectsSortMode.None));
            foreach (var path in seen)
            {
                var go = Game.Prefab(path);
                if (go != null) all.AddRange(go.GetComponentsInChildren<SpawnGroup>(true));
            }
            var paths = all.Where(g => g.prefabs != null).SelectMany(g => g.prefabs).Select(e => e?.prefab?.resourcePath).ToList();
            var scientist = HarmonyLib.AccessTools.Field(typeof(BoatAI), "_scientistPrefab");
            foreach (var e in Game.Entities())
            {
                var ai = Game.Prefab(e.Key)?.GetComponent<BoatAI>();
                if (ai != null && scientist.GetValue(ai) is GameObjectRef r && r.isValid) paths.Add(r.resourcePath);
                paths.Add(e.Key.ToLowerInvariant()); // any NPC prefab: scenarios and admin `spawn` create them directly
            }
            foreach (var path in paths)
            {
                if (string.IsNullOrEmpty(path) || npcs.ContainsKey(path)) continue;
                var go = Game.Prefab(path);
                var npc = go?.GetComponent<NPCPlayer>();
                if (npc == null && go?.GetComponent<Rust.Ai.Gen2.BaseNPC2>() == null) continue;
                var rec = Out.Obj();
                var loadouts = npc?.loadouts ?? new PlayerInventoryProperties[0];
                rec["loadouts"] = loadouts.Length;
                rec["loadoutSets"] = loadouts.Select(Loadout).Cast<object>().ToList();
                var nav = go.GetComponent<BaseNavigator>();
                rec["navmesh"] = go.GetComponent<Rust.Ai.Gen2.RustNavMeshAgent>() != null && (nav == null || nav.CanUseNavMesh);
                // Gen2: BlackboardComponent.InitShared's Random.value; NpcShootingComponent's own gun
                if (go.GetComponent<Rust.Ai.Gen2.BlackboardComponent>() != null) rec["blackboard"] = true;
                var gun = go.GetComponent<Rust.Ai.Gen2.NpcShootingComponent>()?.weaponItemDefinition;
                if (gun != null) rec["weapon"] = gun.shortname;
                npcs[path] = rec;
            }
            return npcs;
        }

        // GiveToPlayer's input: giveBase first, then belt/main/wear, each stripped first when set
        private static SortedDictionary<string, object> Loadout(PlayerInventoryProperties p)
        {
            var rec = Out.Obj();
            if (p == null) return rec;
            rec["name"] = p.niceName;
            rec["giveBase"] = p.giveBase != null ? Loadout(p.giveBase) : null;
            rec["stripBelt"] = p.StripBelt;
            rec["stripMain"] = p.StripMain;
            rec["stripWear"] = p.StripWear;
            rec["belt"] = Items(p.belt);
            rec["main"] = Items(p.main);
            rec["wear"] = Items(p.wear);
            return rec;
        }

        private static List<object> Items(List<PlayerInventoryProperties.ItemAmountSkinned> list)
        {
            var items = new List<object>();
            foreach (var x in list ?? new List<PlayerInventoryProperties.ItemAmountSkinned>())
            {
                var it = Out.Obj();
                it["item"] = x.itemDef != null ? x.itemDef.shortname : null;
                it["amount"] = x.amount;
                it["skin"] = x.skinOverride;
                it["blueprint"] = x.blueprint;
                items.Add(it);
            }
            return items;
        }

        // InitSpawnGroups' walk: spawnedCells in order, each cell's groups by world position
        private static List<object> Dungeons(Ser ser)
        {
            var list = new List<object>();
            foreach (var d in Object.FindObjectsByType<ProceduralDynamicDungeon>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = new SortedDictionary<string, object>();
                rec["$position"] = ser.Value(d.transform.position);
                rec["entrance"] = d.entranceHack != null ? ser.Value(d.entranceHack.transform.position) : null;
                // GenerateGrid's input: baseseed (seed has advanced past it), the grid
                rec["baseseed"] = d.baseseed;
                rec["gridResolution"] = d.gridResolution;
                rec["gridSpacing"] = d.gridSpacing;
                var cells = new List<object>();
                foreach (var c in d.spawnedCells)
                {
                    var cell = new SortedDictionary<string, object>();
                    cell["$position"] = ser.Value(c.transform.position);
                    cell["prefab"] = c.name;
                    var gs = new List<object>();
                    foreach (var g in c.spawnGroups) gs.Add(ser.Value(g.transform.position));
                    cell["groups"] = gs;
                    cells.Add(cell);
                }
                rec["cells"] = cells;
                list.Add(rec);
            }
            return list;
        }

        private static List<object> Wakes(Ser ser)
        {
            var wakes = new List<object>();
            foreach (var w in Object.FindObjectsByType<WakeAIZ>(FindObjectsInactive.Include, FindObjectsSortMode.None))
                wakes.Add(Pose(ser, w, w.transform));
            return wakes;
        }

        /// NoPlayersIOReset: entitiesToReset as $path@$position (Place)
        private static List<object> NoPlayersResets(Ser ser)
        {
            var list = new List<object>();
            var field = typeof(NoPlayersIOReset).GetField("entitiesToReset", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
            foreach (var r in Object.FindObjectsByType<NoPlayersIOReset>(FindObjectsInactive.Include, FindObjectsSortMode.None))
            {
                var rec = Pose(ser, r, r.transform);
                var ents = field?.GetValue(r) as IOEntity[] ?? new IOEntity[0];
                rec["$entities"] = ents.Where(x => x != null).Select(x => Place(x.transform)).ToList();
                list.Add(rec);
            }
            return list;
        }

        /// tools/tap InvokeOrder.Where
        private static string Place(Transform tf)
        {
            var p = tf.position;
            return "/" + VehicleDump.Path(tf, null) + "@" + Bits(p.x) + "," + Bits(p.y) + "," + Bits(p.z);
        }

        private static string Bits(float v) => System.BitConverter.SingleToInt32Bits(v).ToString("x8");

        internal static SortedDictionary<string, object> Local(Ser ser, Object c, Transform tf, Transform root)
        {
            var d = ser.Expand(c);
            d["$type"] = c.GetType().Name;
            d["$path"] = VehicleDump.Path(tf, root);
            d["$active"] = tf.gameObject.activeSelf;
            d["$position"] = ser.Value(root.InverseTransformPoint(tf.position));
            d["$rotation"] = ser.Value(Quaternion.Inverse(root.rotation) * tf.rotation);
            return d;
        }

        private static SortedDictionary<string, object> Pose(Ser ser, Object c, Transform tf)
        {
            var d = ser.Expand(c);
            var root = tf.root;
            d["$type"] = c.GetType().Name;
            d["$path"] = VehicleDump.Path(tf, null);
            d["$active"] = tf.gameObject.activeInHierarchy;
            d["$root"] = root.name;
            d["$position"] = ser.Value(tf.position);
            d["$rotation"] = ser.Value(tf.rotation);
            d["$rootLocalPosition"] = ser.Value(root.InverseTransformPoint(tf.position));
            d["$rootLocalRotation"] = ser.Value(Quaternion.Inverse(root.rotation) * tf.rotation);
            return d;
        }
    }
}
