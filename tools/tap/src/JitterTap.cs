using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// InvokeHandlerBase.DoTick's repeat jitter for networked entities but NPC turrets: each draw as rand
    /// site <c>DoTick/&lt;Type.Method&gt;</c> with the owner's net id (<c>ent</c>), pinned per entity by
    /// rsf-server <c>rand::jitter</c>. The draw is inline in DoTick, so a transpiler swaps the
    /// <c>Random.Range</c> call for <see cref="Jitter"/>, passing the invoke along. The draws come
    /// off Unity's shared stream, so they can't be derived. As `SaveRestore.Save` starts, each
    /// invoke's phase, jittered or not (a loaded save re-runs ServerInit, so ours can't derive either): {"t","tt","clock":"invoke_at","handler","ent","method","at"|"initial",
    /// "repeat","random"} (floats as bits; "at": its due on curList, "initial": still on addList);
    /// NetworkPositionTick's also "stopped" (BaseEntity.ticksSinceStopped) and "changed" (transform.hasChanged):
    /// whether its next ticks send a stop tail.
    /// </summary>
    internal static class JitterTap
    {
        private static readonly Dictionary<System.Type, (FieldInfo cur, FieldInfo add)> Lists = new Dictionary<System.Type, (FieldInfo, FieldInfo)>();

        public static void Arm(Harmony harmony)
        {
            var tr = new HarmonyMethod(typeof(JitterTap), nameof(Transpiler));
            var n = 0;
            foreach (var t in new[] { typeof(InvokeHandler), typeof(InvokeHandlerFixedTime), typeof(InvokeHandlerUnscaledTime) })
            {
                try { harmony.Patch(AccessTools.Method(t.BaseType, "DoTick"), transpiler: tr); n++; }
                catch (System.Exception ex) { Debug.LogWarning("[rsf-tap] jitter not patched on " + t.Name + ": " + ex.Message); }
                var cur = AccessTools.Field(t.BaseType, "curList");
                var add = AccessTools.Field(t.BaseType, "addList");
                if (cur != null && add != null) Lists[t] = (cur, add);
            }
            Debug.Log($"[rsf-tap] jitter: {n} handlers patched");
            var save = AccessTools.Method(typeof(SaveRestore), "Save", new[] { typeof(bool) });
            if (save == null || Lists.Count == 0) { Debug.LogWarning("[rsf-tap] invoke_at sites missing"); return; }
            harmony.Patch(save, prefix: new HarmonyMethod(typeof(JitterTap), nameof(SavePrefix)));
        }

        private static void SavePrefix()
        {
            if (!RandTap.OnMain) return;
            Phases<InvokeHandler>("default");
            Phases<InvokeHandlerFixedTime>("fixed");
            Phases<InvokeHandlerUnscaledTime>("unscaled");
        }

        private static void Phases<T>(string handler) where T : MonoBehaviour
        {
            var h = SingletonComponent<T>.Instance;
            if (h == null || !Lists.TryGetValue(typeof(T), out var f)) return;
            if (f.cur.GetValue(h) is IEnumerable<KeyValuePair<InvokeAction, float>> cur)
                foreach (var kv in cur) Phase(handler, kv.Key, "at", kv.Value);
            if (f.add.GetValue(h) is IEnumerable<InvokeAction> add)
                foreach (var a in add) Phase(handler, a, "initial", a.initial);
        }

        private static void Phase(string handler, InvokeAction a, string key, float v)
        {
            if (!Recorded(a, out var e)) return;
            var m = a.action.Method;
            var sb = new StringBuilder(220).Append(ClockTap.Head()).Append(",\"clock\":\"invoke_at\",\"handler\":\"").Append(handler)
                .Append("\",\"ent\":").Append(e.net.ID.Value.ToString(CultureInfo.InvariantCulture))
                .Append(",\"method\":\"").Append(m.DeclaringType?.Name).Append('.').Append(m.Name).Append('"')
                .Bits(key, v).Bits("repeat", a.repeat).Bits("random", a.random);
            if (m.Name == "NetworkPositionTick")
                sb.Append(",\"stopped\":").Append(TicksSinceStopped(e).ToString(CultureInfo.InvariantCulture))
                    .Append(",\"changed\":").Append(e.transform.hasChanged ? "true" : "false");
            ClockTap.End(sb);
        }

        private static readonly AccessTools.FieldRef<BaseEntity, int> TicksSinceStopped = AccessTools.FieldRefAccess<BaseEntity, int>("ticksSinceStopped");

        /// A networked entity's invoke but an NPC turret's (monuments' NPC turrets alone write ~450 records/s).
        private static bool Recorded(InvokeAction a, out BaseEntity e)
        {
            e = a.sender as BaseEntity;
            return e != null && !(e is NPCAutoTurret) && e.net != null && a.action != null;
        }

        private static IEnumerable<CodeInstruction> Transpiler(IEnumerable<CodeInstruction> instructions)
        {
            var range = AccessTools.Method(typeof(Random), nameof(Random.Range), new[] { typeof(float), typeof(float) });
            var ours = AccessTools.Method(typeof(JitterTap), nameof(Jitter));
            var code = instructions.ToList();
            for (var i = 0; i < code.Count; i++)
            {
                if (!code[i].Calls(range)) continue;
                // the max operand is `invokeAction.random`: the local's load sits just before its ldfld
                var load = code.Take(i).LastOrDefault(c => c.opcode == OpCodes.Ldloca || c.opcode == OpCodes.Ldloca_S || c.opcode == OpCodes.Ldloc || c.opcode == OpCodes.Ldloc_S);
                if (load == null) continue;
                code[i] = new CodeInstruction(OpCodes.Call, ours).MoveLabelsFrom(code[i]);
                code.Insert(i, new CodeInstruction(OpCodes.Ldloc, load.operand));
                i++;
            }
            return code;
        }

        private static float Jitter(float min, float max, InvokeAction a)
        {
            if (!RandTap.OnMain || !Recorded(a, out var e)) return Random.Range(min, max);
            var s0 = Random.state;
            var v = Random.Range(min, max);
            var m = a.action.Method;
            RandTap.Write(new StringBuilder(200).Append("{\"t\":").Append(RandTap.Now())
                .Append(",\"site\":\"DoTick/").Append(m.DeclaringType?.Name).Append('.').Append(m.Name)
                .Append("\",\"depth\":").Append(RandTap.Depth)
                .Append(",\"s0\":").Append(RandTap.Ints(s0)).Append(",\"s1\":").Append(RandTap.Ints(Random.state))
                .Append(",\"ent\":").Append(e.net.ID.Value.ToString(CultureInfo.InvariantCulture)).Append('}').ToString());
            return v;
        }
    }
}
