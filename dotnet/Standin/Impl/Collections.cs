using System;
using System.Collections;
using System.Collections.Generic;
using Rsf.Standin;

/// Facepunch.System's array-backed list; plugins iterate it (BasePlayer.activePlayerList.Values).
public partial class BufferList<T>
{
    public BufferList() : this(8) { }
    public BufferList(int capacity) : this(default(Chain)) => buffer = new T[Math.Max(capacity, 1)];
    public BufferList(T[] array) : this(default(Chain)) { buffer = array; count = array.Length; }

    public int Count => count;
    public int Capacity => buffer.Length;
    public T[] Buffer => buffer;

    public T this[int index]
    {
        get => (uint)index < (uint)count ? buffer[index] : throw new ArgumentOutOfRangeException(nameof(index));
        set { if ((uint)index >= (uint)count) throw new ArgumentOutOfRangeException(nameof(index)); buffer[index] = value; }
    }

    public void Push(T element) => Add(element);
    public T Pop() { var v = buffer[--count]; buffer[count] = default; return v; }

    public void Add(T element)
    {
        if (count == buffer.Length) Resize(Math.Max(buffer.Length * 2, 8));
        buffer[count++] = element;
    }

    public void AddRange(BufferList<T> elements) { for (int i = 0; i < elements.count; i++) Add(elements.buffer[i]); }
    public void AddSpan(Span<T> span) { foreach (var v in span) Add(v); }
    public void AddSpan(ReadOnlySpan<T> span) { foreach (var v in span) Add(v); }

    public Span<T> NewSpan(int length)
    {
        if (count + length > buffer.Length) Resize(Math.Max(buffer.Length * 2, count + length));
        var s = new Span<T>(buffer, count, length);
        count += length;
        return s;
    }

    public bool Remove(T element)
    {
        int i = IndexOf(element);
        if (i < 0) return false;
        RemoveAt(i);
        return true;
    }

    public void RemoveAt(int index)
    {
        Array.Copy(buffer, index + 1, buffer, index, count - index - 1);
        buffer[--count] = default;
    }

    public bool RemoveUnordered(T element)
    {
        int i = IndexOf(element);
        if (i < 0) return false;
        RemoveUnordered(i);
        return true;
    }

    public void RemoveUnordered(int index)
    {
        buffer[index] = buffer[--count];
        buffer[count] = default;
    }

    public void CopyFrom(T[] array) { Clear(); foreach (var v in array) Add(v); }
    public void CopyFrom(List<T> list) { Clear(); foreach (var v in list) Add(v); }
    public int IndexOf(T element) => Array.IndexOf(buffer, element, 0, count);
    public int LastIndexOf(T element) => count == 0 ? -1 : Array.LastIndexOf(buffer, element, count - 1, count);
    public bool Contains(T element) => IndexOf(element) >= 0;
    public void Clear() { Array.Clear(buffer, 0, count); count = 0; }

    public void Resize(int newSize)
    {
        var b = buffer;
        Array.Resize(ref b, newSize);
        buffer = b;
        if (count > newSize) count = newSize;
    }

    public ReadOnlySpan<T> ContentReadOnlySpan() => new(buffer, 0, count);
    public Span<T> ContentSpan() => new(buffer, 0, count);
    public Enumerator GetEnumerator() => new(this);
    IEnumerator<T> IEnumerable<T>.GetEnumerator() => GetEnumerator();
    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();

    public partial struct Enumerator
    {
        public Enumerator(BufferList<T> list) { this.list = list; index = -1; }
        public T Current => list.buffer[index];
        object IEnumerator.Current => Current;
        public bool MoveNext() => ++index < list.count;
        public void Reset() => index = -1;
        public void Dispose() { }
    }
}

/// Insertion-ordered set with O(1) remove (swap with last), as Facepunch's.
public partial class ListHashSet<T>
{
    public ListHashSet() : this(8) { }

    public ListHashSet(int capacity) : this(default(Chain))
    {
        val2idx = new Dictionary<T, int>(capacity);
        idx2val = new Dictionary<int, T>(capacity);
        vals = new BufferList<T>(capacity);
    }

    public BufferList<T> Values => vals;
    public int Count => vals.Count;
    public bool IsReadOnly => false;

    public T this[int index]
    {
        get => vals[index];
        set => ReplaceAt(index, value);
    }

    public void Add(T val) => TryAdd(val);

    public bool TryAdd(T val)
    {
        if (val2idx.ContainsKey(val)) return false;
        val2idx[val] = vals.Count;
        idx2val[vals.Count] = val;
        vals.Add(val);
        return true;
    }

    public void AddRange(List<T> list) { foreach (var v in list) Add(v); }
    public void AddRange(IEnumerable<T> enumerable) { foreach (var v in enumerable) Add(v); }
    public bool Contains(T val) => val2idx.ContainsKey(val);

    public bool Remove(T val)
    {
        if (!val2idx.TryGetValue(val, out var i)) return false;
        Remove(i, val);
        return true;
    }

    public void RemoveAt(int idx) => Remove(idx, vals[idx]);

    public void Remove(int idx_remove, T val_remove)
    {
        int last = vals.Count - 1;
        if (idx_remove != last)
        {
            var moved = vals[last];
            vals[idx_remove] = moved;
            val2idx[moved] = idx_remove;
            idx2val[idx_remove] = moved;
        }
        vals.RemoveAt(last);
        val2idx.Remove(val_remove);
        idx2val.Remove(last);
    }

    public int IndexOf(T item) => val2idx.TryGetValue(item, out var i) ? i : -1;

    public void ReplaceAt(int index, T item)
    {
        val2idx.Remove(vals[index]);
        vals[index] = item;
        val2idx[item] = index;
        idx2val[index] = item;
    }

    public void Insert(int index, T item)
    {
        var all = new List<T>(vals.ContentReadOnlySpan().ToArray());
        all.Insert(index, item);
        Clear();
        AddRange(all);
    }

    public void Clear()
    {
        vals.Clear();
        val2idx.Clear();
        idx2val.Clear();
    }

    public void CopyTo(T[] array, int arrayIndex) => vals.ContentReadOnlySpan().CopyTo(array.AsSpan(arrayIndex));
    public Enumerator GetEnumerator() => new(this);
    IEnumerator<T> IEnumerable<T>.GetEnumerator() => GetEnumerator();
    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();

    public partial struct Enumerator
    {
        public Enumerator(ListHashSet<T> set) { list = set.vals; index = -1; }
        public T Current => list.buffer[index];
        object IEnumerator.Current => Current;
        public bool MoveNext() => ++index < list.count;
        public void Reset() => index = -1;
        public void Dispose() { }
    }
}
