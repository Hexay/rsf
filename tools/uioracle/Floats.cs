using System.Text.Json;
using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>The vectors' float encoding (PROBES.md § Vectors): a small integral value as a number, anything else as its bits.</summary>
internal static class Floats
{
    public static JsonNode Encode(float v)
    {
        bool plain = v == MathF.Truncate(v) && MathF.Abs(v) < 16777216f && !(v == 0f && float.IsNegative(v));
        return plain ? JsonValue.Create((int)v) : JsonValue.Create("0x" + Hex(v));
    }

    public static JsonArray Pair(float x, float y) => [Encode(x), Encode(y)];

    public static float Decode(JsonElement e) =>
        e.ValueKind == JsonValueKind.String ? BitConverter.UInt32BitsToSingle(Convert.ToUInt32(e.GetString()![2..], 16)) : (float)e.GetDouble();

    public static string Hex(float v) => BitConverter.SingleToUInt32Bits(v).ToString("x8");
}

/// <summary>splitmix64: the scenario stream depends on the seed alone, not on the runtime's Random.</summary>
internal sealed class Rng(ulong seed)
{
    ulong _s = seed;

    public ulong Next()
    {
        ulong z = _s += 0x9E3779B97F4A7C15UL;
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9UL;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EBUL;
        return z ^ (z >> 31);
    }

    public double Unit() => (Next() >> 11) * (1.0 / (1UL << 53));

    public int Int(int lo, int hi) => lo + (int)(Next() % (ulong)(hi - lo + 1));

    public bool Chance(double p) => Unit() < p;

    public T Pick<T>(params T[] xs) => xs[Int(0, xs.Length - 1)];
}
