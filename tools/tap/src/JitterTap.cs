using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection.Emit;
using System.Text;
using HarmonyLib;
using UnityEngine;
using Random = UnityEngine.Random;

namespace Rsf.Tap
{
    /// <summary>
    /// InvokeHandlerBase.DoTick's repeat jitter for IO entities but turrets: each draw as rand site
    /// <c>DoTick/&lt;Type.Method&gt;</c> with the owner's net id (<c>ent</c>), pinned per entity by
    /// rsf-server <c>rand::jitter</c>. The draw is inline in DoTick, so a transpiler swaps the
    /// <c>Random.Range</c> call for <see cref="Jitter"/>, passing the invoke along.
    /// </summary>
    internal static class JitterTap
    {
        public static void Arm(Harmony harmony)
        {
            var tr = new HarmonyMethod(typeof(JitterTap), nameof(Transpiler));
            var n = 0;
            foreach (var t in new[] { typeof(InvokeHandler), typeof(InvokeHandlerFixedTime), typeof(InvokeHandlerUnscaledTime) })
            {
                try { harmony.Patch(AccessTools.Method(t.BaseType, "DoTick"), transpiler: tr); n++; }
                catch (System.Exception ex) { Debug.LogWarning("[rsf-tap] jitter not patched on " + t.Name + ": " + ex.Message); }
            }
            Debug.Log($"[rsf-tap] jitter: {n} handlers patched");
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
            // turrets are left out: monuments' NPC turrets alone write ~450 records/s
            if (!RandTap.OnMain || !(a.sender is IOEntity e) || e is AutoTurret || e.net == null || a.action == null) return Random.Range(min, max);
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
