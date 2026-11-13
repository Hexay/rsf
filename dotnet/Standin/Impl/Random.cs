using System;

namespace UnityEngine
{
    /// Unity's global RNG over System.Random (not Unity's xorshift stream: plugins only need draws).
    public static partial class Random
    {
        static System.Random rng = new();

        public static float value => (float)rng.NextDouble();
        public static int seed { get => 0; set => InitState(value); }
        public static void InitState(int seed) => rng = new System.Random(seed);
        public static float Range(float minInclusive, float maxInclusive) => minInclusive + (maxInclusive - minInclusive) * value;

        // Unity swaps reversed bounds and returns min for an empty range.
        public static int RandomRangeInt(int minInclusive, int maxExclusive) =>
            minInclusive == maxExclusive ? minInclusive
            : minInclusive < maxExclusive ? rng.Next(minInclusive, maxExclusive)
            : rng.Next(maxExclusive + 1, minInclusive + 1);

        public static void GetRandomUnitCircle(out Vector2 output)
        {
            float a = Range(0f, 2f * MathF.PI), r = MathF.Sqrt(value);
            output = new Vector2(MathF.Cos(a) * r, MathF.Sin(a) * r);
        }

        public static void get_onUnitCircle_Injected(out Vector2 ret)
        {
            float a = Range(0f, 2f * MathF.PI);
            ret = new Vector2(MathF.Cos(a), MathF.Sin(a));
        }

        public static void get_onUnitSphere_Injected(out Vector3 ret)
        {
            float z = Range(-1f, 1f), a = Range(0f, 2f * MathF.PI), r = MathF.Sqrt(1f - z * z);
            ret = new Vector3(MathF.Cos(a) * r, MathF.Sin(a) * r, z);
        }

        public static void get_insideUnitSphere_Injected(out Vector3 ret)
        {
            get_onUnitSphere_Injected(out var dir);
            ret = dir * MathF.Cbrt(value);
        }

        public static void get_rotation_Injected(out Quaternion ret) => get_rotationUniform_Injected(out ret);

        public static void get_rotationUniform_Injected(out Quaternion ret)
        {
            float u = value, v = Range(0f, 2f * MathF.PI), w = Range(0f, 2f * MathF.PI);
            float a = MathF.Sqrt(1f - u), b = MathF.Sqrt(u);
            ret = new Quaternion(a * MathF.Sin(v), a * MathF.Cos(v), b * MathF.Sin(w), b * MathF.Cos(w));
        }
    }
}
