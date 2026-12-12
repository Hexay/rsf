// Inputs for EmitTests: C# shapes the emitter translates, compiled into this assembly.
#pragma warning disable CS0649, CS8618, CS0414

namespace UnityEngine
{
    public struct Vector3(float x, float y, float z)
    {
        public float x = x, y = y, z = z;
        public static Vector3 operator +(Vector3 a, Vector3 b) => new(a.x + b.x, a.y + b.y, a.z + b.z);
    }

    public struct Ray
    {
        private Vector3 m_Origin;
        private Vector3 m_Direction;
        public Ray(Vector3 origin, Vector3 direction) { m_Origin = origin; m_Direction = direction; }
        public Vector3 origin => m_Origin;
    }
}

namespace EmitFixtures
{
    using System;
    using System.Collections.Generic;
    using UnityEngine;

    public struct Id
    {
        public ulong Value;
    }

    public enum Grade { Twigs, Wood }

    public class Item
    {
        public int amount;
        public Item? parent;
        public Id uid;
        public float health;
        public Vector3 pos;
        public void Touch() { }
        public int? MaybeCount() => amount > 0 ? amount : null;
    }

    public static class Shapes
    {
        public static int Coalesce(Item? i) => i?.parent?.amount ?? 7;

        public static void ConditionalCall(Item? i) => i?.parent?.Touch();

        public static bool LiftedEq(int? a, int? b) => a == b;

        public static int? LiftedAdd(int? a, int b) => a + b;

        public static float? LiftedFloat(float? a, float b) => a * b;

        public static int ValueOr(Item i) => i.MaybeCount().GetValueOrDefault(5) + (i.MaybeCount().HasValue ? 1 : 0);

        public static object BoxInt(int v) => v;

        public static object BoxEnum(Grade g) => g;

        public static int Unbox(object o) => (int)o;

        public static string[] Array3(string a) => new[] { a, "b", "c" };

        public static int SecondAmount(Item[] items) => items[1].amount;

        public static int Counter(List<int> xs)
        {
            var n = 0;
            xs.ForEach(x => n += x);
            return n;
        }

        public static Func<int, bool> Above(int floor) => x => x > floor;

        public static void SetStructField(Item i, ulong v) => i.uid.Value = v;

        public static Id DefaultId() => default;

        public static string GradeName(Grade g) => g.ToString();

        public static string IntName(int v) => v.ToString();

        public static void MoveBy(Item i, Vector3 d) => i.pos += d;

        public static Vector3 RayOrigin(Vector3 a, Vector3 b) => new Ray(a, b).origin;

        public static bool PropertyPattern(object o) => o is Item { amount: > 3 };

        public static float StoreRounds(float a, float b)
        {
            var p = a * b;
            return p + a;
        }

        private static Item? _cached;

        public static Item Cached() => _cached ?? (_cached = new Item());

        public static float ChainStore(Item i, float x)
        {
            var n = i.health = x * 2f;
            return n;
        }

        public static bool DeepOr(string s) =>
            s.StartsWith("a") || s.StartsWith("b") || s.StartsWith("c") || s.StartsWith("d") || s.StartsWith("e") || s.StartsWith("f")
            || s.StartsWith("g") || s.StartsWith("h") || s.StartsWith("i") || s.StartsWith("j") || s.StartsWith("k") || s.StartsWith("l")
            || s.StartsWith("m") || s.StartsWith("n") || s.StartsWith("o") || s.StartsWith("p") || s.StartsWith("q") || s.StartsWith("r")
            || s.StartsWith("s") || s.StartsWith("t") || s.StartsWith("u") || s.StartsWith("v") || s.StartsWith("w") || s.StartsWith("x")
            || s.StartsWith("y") || s.StartsWith("z") || s.Contains("0") || s.Contains("1") || s.Contains("2") || s.Contains("3");

        public static int ByRefLocal(Dictionary<int, int> d)
        {
            d.TryGetValue(1, out var v);
            return v;
        }
    }
}
