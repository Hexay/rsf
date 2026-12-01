using System.Collections;
using System.Collections.Generic;
using System.Reflection;
using Rust.Ai.Gen2;
using UnityEngine;

namespace Rsf.Truth
{
    /// <summary>
    /// gen2.json (docs/server/AI.md § Prefab data): per Gen2 animal prefab (an <c>FSMComponent</c>
    /// on the root) its FSM type and serialized fields (the state members: <c>attack.range</c>,
    /// <c>charge.speed</c> …), <c>SenseComponent</c>, <c>RustNavMeshAgent</c>,
    /// <c>NPCEncounterTimer</c> and <c>BlackboardComponent</c> fields, and every
    /// <c>AnimationClip</c> those reference with its length and frame rate. The FSM graph is code
    /// (<c>InitShared</c>), not here.
    /// </summary>
    internal static class Gen2Dump
    {
        public static void Gen2(Out o)
        {
            var ser = new Ser(maxDepth: 4, maxList: 64);
            var prefabs = new List<object>();
            var clips = Out.Obj();
            var rootMotion = Out.Obj();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var fsm = go != null ? go.GetComponent<FSMComponent>() : null;
                if (fsm == null) continue;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["type"] = go.GetComponent<BaseEntity>()?.GetType().Name;
                rec["fsmType"] = fsm.GetType().Name;
                rec["fsm"] = ser.Fields(fsm);
                rec["senses"] = Part<SenseComponent>(ser, go);
                rec["agent"] = Part<RustNavMeshAgent>(ser, go);
                rec["encounter"] = Part<NPCEncounterTimer>(ser, go);
                rec["blackboard"] = Part<BlackboardComponent>(ser, go);
                rec["rootMotionPlayer"] = Part<RootMotionPlayer>(ser, go);
                Clips(fsm, 0, clips, new HashSet<object>(Ser.RefEq.Instance));
                var rmRefs = Out.Obj();
                Gen2RootMotion.Collect(fsm, "", 0, rmRefs, rootMotion, new HashSet<object>(Ser.RefEq.Instance));
                rec["rootMotionRefs"] = rmRefs;
                prefabs.Add(rec);
            }
            var tree = Out.Obj();
            tree["prefabs"] = prefabs;
            tree["clips"] = clips;
            tree["rootMotion"] = rootMotion;
            tree["teams"] = Teams(ser);
            tree["headDispensers"] = HeadDispensers();
            o.Write("gen2.json", tree, prefabs.Count);
        }

        /// Every entity prefab with a root <c>HeadDispenser</c> (the corpses): its
        /// <c>SourceEntity</c> prefab, whose <c>SenseComponent</c> team
        /// <c>SenseComponent.TickFoodDetection</c> compares (<c>InSameTeam</c>).
        private static List<object> HeadDispensers()
        {
            var list = new List<object>();
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                var hd = go != null ? go.GetComponent<HeadDispenser>() : null;
                if (hd == null) continue;
                var src = hd.SourceEntity != null && hd.SourceEntity.isValid ? hd.SourceEntity.resourcePath : null;
                var rec = Out.Obj();
                rec["path"] = e.Key;
                rec["prefabID"] = e.Value;
                rec["source"] = src;
                rec["sourceID"] = src != null ? (object)StringPool.Get(src) : null;
                var sgo = src != null ? Game.Prefab(src) : null;
                var sense = sgo != null ? sgo.GetComponent<SenseComponent>() : null;
                rec["sourceTeam"] = sense != null && sense.Team != null ? sense.Team.name : null;
                list.Add(rec);
            }
            return list;
        }

        /// Every NPCTeam asset by name (loaded ones, plus any a SenseComponent's team reaches through
        /// attacks/fears): its serialized fields, lists in source order (StanceToward's Contains order).
        private static SortedDictionary<string, object> Teams(Ser ser)
        {
            var found = new List<NPCTeam>(Resources.FindObjectsOfTypeAll<NPCTeam>());
            foreach (var e in Game.Entities())
            {
                var go = Game.Prefab(e.Key);
                foreach (var s in go != null ? go.GetComponentsInChildren<SenseComponent>(true) : new SenseComponent[0])
                    if (s.Team != null) found.Add(s.Team);
            }
            var teams = Out.Obj();
            for (var i = 0; i < found.Count; i++)
            {
                var t = found[i];
                if (t == null || teams.ContainsKey(t.name)) continue;
                teams[t.name] = ser.Fields(t);
                found.AddRange(t.attacks);
                found.AddRange(t.fears);
            }
            return teams;
        }

        private static object Part<T>(Ser ser, GameObject go) where T : Component
        {
            var c = go.GetComponent<T>();
            return c != null ? ser.Fields(c) : null;
        }

        /// Every AnimationClip reachable from <paramref name="o"/>'s serialized fields (plain
        /// objects and lists, 4 levels), by name.
        private static void Clips(object o, int depth, SortedDictionary<string, object> clips, HashSet<object> seen)
        {
            if (o == null || depth > 4 || !seen.Add(o)) return;
            foreach (var f in Ser.FieldsOf(o.GetType()))
            {
                var v = f.GetValue(o);
                if (IsClip(v)) Clip((Object)v, clips);
                else if (v is IEnumerable seq && !(v is string))
                {
                    foreach (var x in seq)
                        if (IsClip(x)) Clip((Object)x, clips);
                        else if (x != null && !(x is Object) && !x.GetType().IsPrimitive) Clips(x, depth + 1, clips, seen);
                }
                else if (v != null && !(v is Object) && !v.GetType().IsValueType && !(v is string)) Clips(v, depth + 1, clips, seen);
            }
        }

        // AnimationClip lives in UnityEngine.AnimationModule, which the mod doesn't reference
        private static bool IsClip(object v) => v is Object uo && Ser.Alive(uo) && uo.GetType().Name == "AnimationClip";

        private static void Clip(Object c, SortedDictionary<string, object> clips)
        {
            if (clips.ContainsKey(c.name)) return;
            var t = c.GetType();
            var r = Out.Obj();
            r["length"] = t.GetProperty("length")?.GetValue(c);
            r["frameRate"] = t.GetProperty("frameRate")?.GetValue(c);
            clips[c.name] = r;
        }
    }
}
