using System.Runtime.Loader;
using Shim = UnityEngine.Mathf;

namespace UiOracle;

/// <summary>The shim's Mathf against the install's managed Mathf (loaded apart, under its own name), bit for bit.</summary>
internal static class MathCheck
{
    public static int Run(string coreModule)
    {
        var real = new AssemblyLoadContext("install").LoadFromAssemblyPath(Path.GetFullPath(coreModule)).GetType("UnityEngine.Mathf", throwOnError: true)!;
        var clamp = real.GetMethod("Clamp", [typeof(float), typeof(float), typeof(float)])!.CreateDelegate<Func<float, float, float, float>>();
        var max = real.GetMethod("Max", [typeof(float), typeof(float)])!.CreateDelegate<Func<float, float, float>>();
        var min = real.GetMethod("Min", [typeof(float), typeof(float)])!.CreateDelegate<Func<float, float, float>>();
        var maxI = real.GetMethod("Max", [typeof(int), typeof(int)])!.CreateDelegate<Func<int, int, int>>();
        var minI = real.GetMethod("Min", [typeof(int), typeof(int)])!.CreateDelegate<Func<int, int, int>>();
        var ceil = real.GetMethod("Ceil", [typeof(float)])!.CreateDelegate<Func<float, float>>();
        var floorToInt = real.GetMethod("FloorToInt", [typeof(float)])!.CreateDelegate<Func<float, int>>();

        float[] special = [0f, -0f, 1f, -1f, 0.5f, float.Epsilon, float.MaxValue, float.MinValue, float.PositiveInfinity, float.NegativeInfinity, float.NaN, 2147483648f, -2147483904f];
        var r = new Rng(7);
        float Next() => r.Chance(0.2) ? r.Pick(special) : r.Chance(0.5) ? BitConverter.UInt32BitsToSingle((uint)r.Next()) : (float)(r.Unit() * 4000 - 2000);
        int bad = 0;
        const int n = 200_000;
        for (int i = 0; i < n; i++)
        {
            float a = Next(), b = Next(), c = Next();
            int x = (int)r.Next(), y = (int)r.Next();
            bad += Same(clamp(a, b, c), Shim.Clamp(a, b, c)) & Same(max(a, b), Shim.Max(a, b)) & Same(min(a, b), Shim.Min(a, b)) & Same(ceil(a), Shim.Ceil(a))
                && maxI(x, y) == Shim.Max(x, y) && minI(x, y) == Shim.Min(x, y) && floorToInt(a) == Shim.FloorToInt(a) ? 0 : 1;
        }
        Console.WriteLine($"mathcheck: {n} draws x 7 fns, {bad} differ");
        return bad == 0 ? 0 : 1;
    }

    static bool Same(float a, float b) => BitConverter.SingleToUInt32Bits(a) == BitConverter.SingleToUInt32Bits(b);
}
