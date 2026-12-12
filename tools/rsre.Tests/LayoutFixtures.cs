// Stand-ins with Unity's full names, so LayoutRules classifies them as it does the real ones (Vector3: EmitFixtures.cs).
#pragma warning disable CS0414, CS0169, CS0649, CS8618

namespace UnityEngine
{
    public class Object;
    public class MonoBehaviour : Object;
    public class ScriptableObject : Object;
    public class GameObject : Object;
    public class SerializeField : Attribute;
    public class SerializeReference : Attribute;
}

namespace LayoutFixtures
{
    using UnityEngine;

    public enum Rarity : byte { None, Common = 5 }

    [Flags]
    public enum Mask { A = 1, B = 2 }

    [Serializable]
    public struct Range
    {
        public float min;
        public float max;
        [NonSerialized] public int skipped;
    }

    [Serializable]
    public class Slot<T>
    {
        public T value;
        public List<Slot<T>> children;
    }

    public class Unmarked { public int x; }

    public interface IThing;

    public abstract class BaseThing<T> : MonoBehaviour
    {
        public T first;
        [SerializeField] private int hidden;
        private int unseen;
    }

    public class Thing : BaseThing<Rarity>
    {
        public const int Constant = 1;
        public static int Static;
        public readonly int ReadOnly;
        private int priv;
        public int[] ints;
        public List<Range> ranges;
        public int[][] jagged;
        public List<List<int>> nested;
        public Dictionary<string, int> map;
        public Unmarked unmarked;
        public Action callback;
        public DateTime date;
        public IThing bare;
        public GameObject go;
        public Thing self;
        public Vector3 pos;
        [SerializeReference] public IThing iface;
        public Slot<int> slot;
        public Mask mask;
        [field: SerializeField] public int Auto { get; private set; }
    }

    public class Data : ScriptableObject
    {
        public string title;
    }

    public class Generic<T> : MonoBehaviour;

    public class Outer
    {
        public class Inner : MonoBehaviour;
    }
}
