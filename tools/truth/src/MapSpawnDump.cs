using System;
using System.Collections.Generic;
using System.Linq;
using HarmonyLib;

namespace Rsf.Truth
{
    /// <summary>
    /// mapspawn.json: a fresh world's `SaveRestore.SpawnMapEntities` (ServerMgr, no save loaded).
    /// `entities`: every listed map entity, sorted by `key` (tools/tap SpawnOrder's order), with its
    /// pre-spawn prefab/pose, `skip` (why SpawnAsMapEntity passed it), `kept` (mapentities.json's
    /// DisableSave filter), then its uid, flags, health and parent once spawned. `spawned`: every
    /// uid taken during the call, in order (map entities and what their ServerInits made).
    /// Empty when the boot loaded a save.
    /// </summary>
    internal static class MapSpawnDump
    {
        private static readonly List<(BaseEntity e, SortedDictionary<string, object> rec)> Recs =
            new List<(BaseEntity, SortedDictionary<string, object>)>();
        private static ulong _first;
        private static ulong _last;

        public static void Arm(Harmony h)
        {
            var m = AccessTools.Method(typeof(SaveRestore), nameof(SaveRestore.SpawnMapEntities));
            h.Patch(m, prefix: new HarmonyMethod(typeof(MapSpawnDump), nameof(Prefix)),
                postfix: new HarmonyMethod(typeof(MapSpawnDump), nameof(Postfix)));
        }

        private static void Prefix(List<BaseEntity> entities)
        {
            try
            {
                SpawnPointDump.Snapshot();
                _first = Network.Net.sv?.GetLastUIDGiven() ?? 0;
                for (int i = 0; i < entities.Count; i++)
                {
                    var e = entities[i];
                    var rec = Out.Obj();
                    rec["index"] = i;
                    if (e == null) { rec["skip"] = "null"; Recs.Add((null, rec)); continue; }
                    var p = e.transform.position;
                    var r = e.transform.rotation;
                    var s = e.transform.lossyScale;
                    rec["key"] = e.PrefabName + "@" + Hex(p.x) + "," + Hex(p.y) + "," + Hex(p.z);
                    rec["prefabID"] = e.prefabID;
                    rec["prefab"] = e.PrefabName;
                    rec["type"] = e.GetType().Name;
                    rec["pos"] = new[] { p.x, p.y, p.z };
                    rec["rot"] = new[] { r.x, r.y, r.z, r.w };
                    if (s != UnityEngine.Vector3.one) rec["scale"] = new[] { s.x, s.y, s.z };
                    rec["kept"] = !e.enableSaving && e.GetComponent<DisableSave>() != null;
                    var tp = e.transform.parent;
                    var pe = tp != null ? tp.GetComponentInParent<BaseEntity>() : null;
                    if (e.net != null) rec["skip"] = "net";
                    else if (e.IsDestroyed) rec["skip"] = "destroyed";
                    else if (pe != null) { rec["skip"] = "parent"; rec["sceneParent"] = pe.PrefabName; }
                    if (e is ApartmentRoom room) rec["roomNumber"] = room.RoomNumber;
                    if (e is IOEntity io && SceneSlots(io) is { } slots) rec["ioSlots"] = slots;
                    Recs.Add((e, rec));
                }
            }
            catch (Exception ex) { UnityEngine.Debug.LogError("[rsf-truth] mapspawn prefix: " + ex); }
        }

        private static void Postfix()
        {
            try
            {
                _last = Network.Net.sv?.GetLastUIDGiven() ?? 0;
                foreach (var (e, rec) in Recs)
                {
                    if (e == null || e.net == null) continue;
                    rec["uid"] = e.net.ID.Value;
                    rec["flags"] = (int)e.flags;
                    if (e is BaseCombatEntity c) rec["health"] = c.health;
                    if (e.skinID != 0) rec["skin"] = e.skinID;
                    var parent = e.GetParentEntity();
                    if (parent != null && parent.net != null) rec["parent"] = parent.net.ID.Value;
                    // tap InvokeOrder.Where's hierarchy part: only when not "/" + the prefab path
                    var path = HierarchyPath(e.transform);
                    if (path != "/" + e.PrefabName) rec["goPath"] = path;
                    if (e is NPCVendingMachine vm) Shop(vm, rec);
                    if (e is IOEntity io)
                    {
                        var ins = Wires(io.inputs);
                        var outs = Wires(io.outputs);
                        if (ins.Count > 0) rec["ioInputs"] = ins;
                        if (outs.Count > 0) rec["ioOutputs"] = outs;
                    }
                }
            }
            catch (Exception ex) { UnityEngine.Debug.LogError("[rsf-truth] mapspawn postfix: " + ex); }
        }

        /// A monument's machine can carry its own orders and name (scene-serialized): what differs from its prefab.
        internal static void Shop(NPCVendingMachine vm, SortedDictionary<string, object> rec)
        {
            var def = GameManager.server.FindPrefab(vm.PrefabName)?.GetComponent<NPCVendingMachine>();
            if (vm.vendingOrders != null && vm.vendingOrders != def?.vendingOrders) rec["vendingOrders"] = vm.vendingOrders.name;
            var token = VendingDump.Token(vm);
            if (token != null && (def == null || token != VendingDump.Token(def))) rec["translationToken"] = token;
            var alt = vm.alternativeVendingOrders ?? new NPCVendingOrder[0];
            if (!alt.SequenceEqual(def?.alternativeVendingOrders ?? new NPCVendingOrder[0]))
                rec["alternativeVendingOrders"] = alt.Select(o => o != null ? o.name : null).ToList();
        }

        private static string HierarchyPath(UnityEngine.Transform t)
        {
            var sb = new System.Text.StringBuilder();
            for (; t != null; t = t.parent) sb.Insert(0, "/" + t.name);
            return sb.ToString();
        }

        /// The scene instance's slot arrays when their lengths differ from the prefab's (a monument's
        /// generator with 8 outputs over the prefab's 6): `{inputs, outputs}` in entities.json's slot form.
        internal static SortedDictionary<string, object> SceneSlots(IOEntity io)
        {
            var def = GameManager.server.FindPrefab(io.PrefabName)?.GetComponent<IOEntity>();
            int Len(IOEntity.IOSlot[] s) => s?.Length ?? 0;
            if (def != null && Len(io.inputs) == Len(def.inputs) && Len(io.outputs) == Len(def.outputs)) return null;
            var o = Out.Obj();
            o["inputs"] = Slots(io.inputs);
            o["outputs"] = Slots(io.outputs);
            return o;
        }

        private static List<SortedDictionary<string, object>> Slots(IOEntity.IOSlot[] slots)
        {
            var list = new List<SortedDictionary<string, object>>();
            foreach (var s in slots ?? new IOEntity.IOSlot[0])
            {
                var w = Out.Obj();
                w["niceName"] = s.niceName;
                w["type"] = s.type.ToString();
                w["wireColour"] = s.wireColour.ToString();
                w["lineThickness"] = s.lineThickness;
                w["mainPowerSlot"] = s.mainPowerSlot;
                w["rootConnectionsOnly"] = s.rootConnectionsOnly;
                var h = s.handlePosition;
                var hp = Out.Obj();
                hp["x"] = h.x; hp["y"] = h.y; hp["z"] = h.z;
                w["handlePosition"] = hp;
                list.Add(w);
            }
            return list;
        }

        /// Connected slots: {slot, to (the far end's map key, else its prefab), toSlot}.
        private static List<SortedDictionary<string, object>> Wires(IOEntity.IOSlot[] slots)
        {
            var list = new List<SortedDictionary<string, object>>();
            for (int i = 0; i < (slots?.Length ?? 0); i++)
            {
                var to = slots[i].connectedTo?.Get(true);
                if (to == null) continue;
                var w = Out.Obj();
                w["slot"] = i;
                var p = to.transform.position;
                w["to"] = to.PrefabName + "@" + Hex(p.x) + "," + Hex(p.y) + "," + Hex(p.z);
                w["toSlot"] = slots[i].connectedToSlot;
                list.Add(w);
            }
            return list;
        }

        public static void MapSpawn(Out o)
        {
            var spawned = new List<SortedDictionary<string, object>>();
            for (ulong uid = _first + 1; uid <= _last; uid++)
            {
                var rec = Out.Obj();
                rec["uid"] = uid;
                if (BaseNetworkable.serverEntities.Find(new NetworkableId(uid)) is BaseEntity e)
                {
                    var p = e.transform.position;
                    rec["prefab"] = e.PrefabName;
                    rec["pos"] = new[] { p.x, p.y, p.z };
                    var parent = e.GetParentEntity();
                    if (parent != null && parent.net != null) rec["parent"] = parent.net.ID.Value;
                }
                spawned.Add(rec);
            }
            var sorted = Recs.Select(x => x.rec)
                .OrderBy(r => r.TryGetValue("key", out var k) ? (string)k : "", StringComparer.Ordinal).ToList();
            var tree = Out.Obj();
            tree["seed"] = World.Seed;
            tree["size"] = World.Size;
            tree["firstUid"] = _first + 1;
            tree["lastUid"] = _last;
            tree["entities"] = sorted;
            tree["spawned"] = spawned;
            o.Write($"mapspawn.{World.Size}.{World.Seed}.json", tree, sorted.Count);
        }

        private static string Hex(float v) => BitConverter.SingleToInt32Bits(v).ToString("x8");
    }
}
