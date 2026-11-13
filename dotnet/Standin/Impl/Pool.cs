using System.Collections.Generic;

namespace Facepunch
{
    /// No pooling: Get allocates, Free drops the reference (vanilla also nulls the caller's ref).
    public static partial class Pool
    {
        public static T Get<T>() where T : class, new() => new T();
        public static void Free<T>(ref T obj) where T : class, IPooled, new() => obj = null;
        public static void Free<T>(ref List<T> obj, bool freeElements = false) where T : class, IPooled, new() => obj = null;
        public static void Free<T>(ref HashSet<T> obj, bool freeElements = false) where T : class, IPooled, new() => obj = null;
        public static void Free<TKey, TVal>(ref Dictionary<TKey, TVal> dict, bool freeElements = false) where TVal : class, IPooled, new() => dict = null;
        public static void Free<T>(ref BufferList<T> obj, bool freeElements = false) where T : class, IPooled, new() => obj = null;
        public static void Free<TKey, TVal>(ref ListDictionary<TKey, TVal> dict, bool freeElements = false) where TVal : class, IPooled, new() => dict = null;
        public static void Free<T>(ref Queue<T> obj, bool freeElements = false) where T : class, IPooled, new() => obj = null;
        public static void Free<T>(ref ListHashSet<T> obj, bool freeElements = false) where T : class, IPooled, new() => obj = null;
        public static void FreeUnsafe<T>(ref T obj) where T : class, new() => obj = null;
        public static void FreeUnmanaged(ref System.IO.MemoryStream obj) => obj = null;
        public static void FreeUnmanaged(ref System.Text.StringBuilder obj) => obj = null;
        public static void FreeUnmanaged(ref System.Diagnostics.Stopwatch obj) => obj = null;
        public static void FreeUnmanaged<T>(ref List<T> obj) => obj = null;
        public static void FreeUnmanaged<T>(ref HashSet<T> obj) => obj = null;
        public static void FreeUnmanaged<TKey, TVal>(ref Dictionary<TKey, TVal> dict) => dict = null;
        public static void FreeUnmanaged<T>(ref BufferList<T> obj) => obj = null;
        public static void FreeUnmanaged<TKey, TVal>(ref ListDictionary<TKey, TVal> dict) => dict = null;
        public static void FreeUnmanaged<T>(ref Queue<T> obj) => obj = null;
        public static void FreeUnmanaged<T>(ref ListHashSet<T> obj) => obj = null;
        public static void FreeInternal<T>(ref T obj) where T : class, new() => obj = null;
    }
}
