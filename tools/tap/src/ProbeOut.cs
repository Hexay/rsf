using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using HarmonyLib;

namespace Rsf.Tap
{
    /// <summary>
    /// What a probed call hands back through `out` and `ref` params: one finalizer per param position, run before
    /// the one that writes the record. Never `__args` there: Harmony fills it before the call and writes it back
    /// after a patch that takes it, so the caller would get the entry values (tools/tap.Tests ProbeOutTests).
    /// </summary>
    internal static partial class ProbeTap
    {
        private static (string, int)[] Outs(MethodInfo m) =>
            m.GetParameters()
                .Where(p => p.ParameterType.IsByRef && !p.IsIn && !p.ParameterType.GetElementType().IsByRefLike && p.Position < OutHms.Length)
                .Select(p => (p.Name, p.Position)).ToArray();

        private static void Exit(Call call, int i, object value)
        {
            if (call == null || call.Skip || call.Silent) return;
            (call.Exit ??= new Dictionary<int, object>())[i] = value;
        }

        private static readonly HarmonyMethod[] OutHms = Enumerable.Range(0, 12)
            .Select(i => new HarmonyMethod(typeof(ProbeTap), "Out" + i) { priority = Priority.First }).ToArray();

        private static void Out0(Call __state, object __0) => Exit(__state, 0, __0);
        private static void Out1(Call __state, object __1) => Exit(__state, 1, __1);
        private static void Out2(Call __state, object __2) => Exit(__state, 2, __2);
        private static void Out3(Call __state, object __3) => Exit(__state, 3, __3);
        private static void Out4(Call __state, object __4) => Exit(__state, 4, __4);
        private static void Out5(Call __state, object __5) => Exit(__state, 5, __5);
        private static void Out6(Call __state, object __6) => Exit(__state, 6, __6);
        private static void Out7(Call __state, object __7) => Exit(__state, 7, __7);
        private static void Out8(Call __state, object __8) => Exit(__state, 8, __8);
        private static void Out9(Call __state, object __9) => Exit(__state, 9, __9);
        private static void Out10(Call __state, object __10) => Exit(__state, 10, __10);
        private static void Out11(Call __state, object __11) => Exit(__state, 11, __11);
    }
}
