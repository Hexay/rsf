using System.Collections.Generic;
using System.Linq;
using System.Reflection.Emit;
using System.Security.Cryptography;
using System.Text;
using Facepunch.CardGames;
using HarmonyLib;
using UnityEngine;

namespace Rsf.Tap
{
    /// <summary>
    /// <c>StackOfCards.ShuffleDeck</c>'s draws. They come from the OS (<c>RandomNumberGenerator.GetInt32</c>), so no
    /// Random.State holds them: a transpiler routes the call through <see cref="Draw"/>, which draws the same way and keeps
    /// the value. {"t","tt","clock":"shuffle","ent":&lt;cards in the deck&gt;,"rts":[draws in order]} per shuffle.
    /// </summary>
    internal static class ShuffleTap
    {
        private static readonly List<int> Draws = new List<int>();

        public static void Arm(Harmony harmony)
        {
            var shuffle = AccessTools.Method(typeof(StackOfCards), nameof(StackOfCards.ShuffleDeck));
            harmony.Patch(shuffle, prefix: new HarmonyMethod(typeof(ShuffleTap), nameof(Prefix)),
                postfix: new HarmonyMethod(typeof(ShuffleTap), nameof(Postfix)), transpiler: new HarmonyMethod(typeof(ShuffleTap), nameof(Transpiler)));
        }

        private static void Prefix() => Draws.Clear();

        private static void Postfix()
        {
            if (!RandTap.OnMain || Draws.Count == 0) return;
            ClockTap.End(new StringBuilder(1024).Append(ClockTap.Head()).Append(",\"clock\":\"shuffle\",\"ent\":").Append(Draws.Count + 1)
                .Append(",\"rts\":[").Append(string.Join(",", Draws)).Append(']'));
        }

        private static IEnumerable<CodeInstruction> Transpiler(IEnumerable<CodeInstruction> instructions)
        {
            var os = AccessTools.Method(typeof(RandomNumberGenerator), nameof(RandomNumberGenerator.GetInt32), new[] { typeof(int) });
            var code = instructions.ToList();
            var calls = code.Where(c => c.Calls(os)).ToList();
            if (calls.Count != 1) Debug.LogWarning($"[rsf-tap] shuffle: {calls.Count} draws in ShuffleDeck, 1 expected");
            foreach (var c in calls) (c.opcode, c.operand) = (OpCodes.Call, AccessTools.Method(typeof(ShuffleTap), nameof(Draw)));
            return code;
        }

        private static int Draw(int toExclusive)
        {
            var v = RandomNumberGenerator.GetInt32(toExclusive);
            Draws.Add(v);
            return v;
        }
    }
}
