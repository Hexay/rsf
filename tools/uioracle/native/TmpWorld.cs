using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using UnityEngine;

namespace UiNative;

public sealed class NMaterial : NObj
{
    public NObj Shader;
    public Dictionary<int, float> Floats = new();
    public Dictionary<int, Color> Colors = new();
    public Dictionary<int, NObj> Textures = new();
    public HashSet<string> Keywords = new();
}

public sealed class NTexture : NObj
{
    public int Width;
    public int Height;
}

public sealed class NMesh : NObj
{
    public Dictionary<UnityEngine.Rendering.VertexAttribute, Array> Channels = new();
    public Array Indices = Array.Empty<int>();
}

/// <summary>
/// What TextMeshPro needs of Unity's asset side: named objects, a material's property bag, a mesh's
/// streams. OUR model, plain stores (docs/client/UI-PORT.md § TextMeshPro).
/// </summary>
public static unsafe class TmpWorld
{
    static readonly Dictionary<IntPtr, string> Names = new();
    static readonly Dictionary<string, int> PropertyIds = new();

    /// A Unity object with no constructor of its own here (Shader, Texture2D).
    public static T New<T>(NObj model = null) where T : UnityEngine.Object
    {
        var o = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(o);
        World.Register(model ?? new NObj(), o);
        return o;
    }

    public static Texture2D Texture(int width, int height) => New<Texture2D>(new NTexture { Width = width, Height = height });

    static readonly System.Reflection.FieldInfo CachedPtr =
        typeof(UnityEngine.Object).GetField("m_CachedPtr", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);

    public static NMesh Model(Mesh m) => World.Get<NMesh>((IntPtr)CachedPtr.GetValue(m));

    public static NMaterial Model(Material m) => World.Get<NMaterial>((IntPtr)CachedPtr.GetValue(m));

    /// GetComponentsInParent's list form: self first, then each ancestor; an inactive object is skipped unless asked for.
    internal static Array FillFromParents(NGameObject g, Type type, bool includeInactive, object resultList)
    {
        var list = (System.Collections.IList)resultList;
        list.Clear();
        for (var t = g.Transform; t is not null; t = t.Parent)
        {
            if (!includeInactive && !t.Go.ActiveInHierarchy) continue;
            foreach (var c in t.Go.Components.Where(c => type.IsInstanceOfType(c.Managed))) list.Add(c.Managed);
        }
        return null;
    }

    internal static string Name(IntPtr self) => Names.GetValueOrDefault(self, "");

    internal static void SetName(IntPtr self, string name) => Names[self] = name;

    internal static int PropertyId(string name)
    {
        if (!PropertyIds.TryGetValue(name, out int id)) PropertyIds[name] = id = PropertyIds.Count + 1;
        return id;
    }

    /// Unity's ManagedSpanWrapper: { char* begin; int length }.
    internal static string In(IntPtr wrapper)
    {
        char* begin = *(char**)wrapper;
        return begin is null ? null : new string(begin, 0, *(int*)(wrapper + IntPtr.Size));
    }

    /// The caller frees `begin` through BindingsAllocator.Free.
    internal static void Out(IntPtr wrapper, string value)
    {
        if (string.IsNullOrEmpty(value))
        {
            *(char**)wrapper = value is null ? null : (char*)1;
            *(int*)(wrapper + IntPtr.Size) = 0;
            return;
        }
        *(char**)wrapper = (char*)Marshal.StringToHGlobalUni(value);
        *(int*)(wrapper + IntPtr.Size) = value.Length;
    }
}
