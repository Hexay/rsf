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

    public struct Bounds
    {
        private Vector3 m_Center;
        private Vector3 m_Extents;
        public Vector3 min { get => m_Center; set => m_Center = value; }
    }

    public static class Mathf
    {
        public static int Min(params int[] values) => values.Length;
    }
}

/// <summary>A Facepunch-style managed math helper (global namespace, as in the game).</summary>
public static class Mathx
{
    public static float Twice(float x) => x * 2f;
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

        public static float Helper(float x) => Mathx.Twice(x);

        public static int Guarded(Item i)
        {
            try
            {
                i.Touch();
            }
            catch (InvalidOperationException)
            {
                return 1;
            }
            catch (Exception)
            {
                return 2;
            }
            return 0;
        }

        private static void Bump(ref int x) => x++;

        private static void BumpAndSet(ref int x, Item i)
        {
            x++;
            i.amount = 3;
        }

        public static void BumpAmount(Item i) => Bump(ref i.amount);

        public static void BumpAliased(Item i) => BumpAndSet(ref i.amount, i);

        public static Bounds Shift(Bounds b, Vector3 d)
        {
            b.min += d;
            return b;
        }

        public static int MinOf(int a, int b, int c) => Mathf.Min(a, b, c);
    }
}
