using System.Collections;
using System.Reflection;
using System.Runtime.InteropServices;
using UnityEngine;

namespace UiNative;

public class NObj
{
    public IntPtr Ptr;
    public UnityEngine.Object Managed;
    public GCHandle Handle;
}

public sealed class NGameObject : NObj
{
    public bool ActiveSelf = true;
    public bool Live;
    public NTransform Transform;
    public readonly List<NComponent> Components = new();

    public bool ActiveInHierarchy
    {
        get
        {
            for (var t = Transform; t is not null; t = t.Parent)
                if (!t.Go.ActiveSelf) return false;
            return true;
        }
    }
}

public class NComponent : NObj
{
    public NGameObject Go;
    public bool Enabled = true;
    public bool Awake;
    public bool OnEnableCalled;
    public bool Started;
}

public sealed class NTransform : NComponent
{
    public NTransform Parent;
    public readonly List<NTransform> Children = new();
    public Vector3 LocalScale = new(1f, 1f, 1f);
    public Vector3 LocalPosition;
    public Quaternion LocalRotation = Quaternion.identity;
    public Vector2 AnchorMin = new(0.5f, 0.5f);
    public Vector2 AnchorMax = new(0.5f, 0.5f);
    public Vector2 Pivot = new(0.5f, 0.5f);
    public Vector2 SizeDelta = new(100f, 100f);
    public Vector2 AnchoredPosition;
    public Rect Rect;
    public bool SendChildDimensionsChange;
}

public sealed class NCanvas : NComponent
{
    public RenderMode RenderMode;
    public float ScaleFactor = 1f;
    public float ReferencePixelsPerUnit = 100f;
    public int TargetDisplay;
}

/// <summary>
/// The stand-in for Unity's native object model and player loop. Everything here is OUR model: no DLL
/// judges it (docs/client/UI-PORT.md § Native model lists each rule).
/// </summary>
public static class World
{
    const BindingFlags Declared = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly;

    static readonly FieldInfo CachedPtr = typeof(UnityEngine.Object).GetField("m_CachedPtr", BindingFlags.Instance | BindingFlags.NonPublic);
    static readonly Dictionary<IntPtr, NObj> Objects = new();
    static readonly Dictionary<(Type, string), MethodInfo> Messages = new();
    static readonly List<NComponent> PendingStart = new();
    static readonly List<(NComponent Owner, IEnumerator Routine)> Coroutines = new();
    static int _nextId = 1;

    /// Debug.Log* and swallowed exceptions since the last Reset.
    public static readonly List<string> Log = new();

    public static Vector2 ScreenSize = new(1920f, 1080f);
    public static float Dpi = 96f;

    /// `Time.unscaledDeltaTime` of the frame being run: a scenario input.
    public static float UnscaledDeltaTime;

    /// Every GameObject since the last Reset, in creation order.
    internal static readonly List<NGameObject> Created = new();

    internal static T Register<T>(T n, UnityEngine.Object managed) where T : NObj
    {
        n.Ptr = Marshal.AllocHGlobal(16);
        Marshal.WriteInt64(n.Ptr, 0);
        Marshal.WriteInt32(n.Ptr, _nextId++);
        n.Managed = managed;
        n.Handle = GCHandle.Alloc(managed);
        CachedPtr.SetValue(managed, n.Ptr);
        Objects[n.Ptr] = n;
        return n;
    }

    internal static T Get<T>(IntPtr p) where T : NObj => (T)Objects[p];

    internal static IntPtr HandleOf(NObj n) => n is null ? IntPtr.Zero : GCHandle.ToIntPtr(n.Handle);

    public static NTransform Model(Transform t) => Get<NTransform>((IntPtr)CachedPtr.GetValue(t));

    public static NCanvas Model(Canvas c) => Get<NCanvas>((IntPtr)CachedPtr.GetValue(c));

    /// Destroys every object; a rebuilder still queued for one sees a dead reference and is purged.
    public static void Reset()
    {
        foreach (var g in Objects.Values.OfType<NGameObject>().Where(g => g.Transform.Parent is null && g.Live && g.ActiveSelf).ToArray()) Deactivate(g);
        foreach (var n in Objects.Values)
        {
            CachedPtr.SetValue(n.Managed, IntPtr.Zero);
            n.Handle.Free();
            Marshal.FreeHGlobal(n.Ptr);
        }
        Objects.Clear();
        Created.Clear();
        UnscaledDeltaTime = 0f;
        PendingStart.Clear();
        Coroutines.Clear();
        Canvas.ForceUpdateCanvases();
        Log.Clear();
    }

    /// A loaded hierarchy comes alive: per object, parents first, Awake then OnEnable per component.
    public static void Activate(GameObject root)
    {
        var g = Get<NGameObject>((IntPtr)CachedPtr.GetValue(root));
        MarkLive(g);
        Activate(g);
    }

    static void MarkLive(NGameObject g)
    {
        g.Live = true;
        foreach (var c in g.Transform.Children) MarkLive(c.Go);
    }

    internal static void Activate(NGameObject g)
    {
        if (!g.ActiveInHierarchy) return;
        foreach (var c in g.Components.ToArray()) Enable(c);
        foreach (var c in g.Transform.Children.ToArray()) Activate(c.Go);
    }

    internal static void Enable(NComponent c)
    {
        if (c.Managed is not MonoBehaviour) return;
        if (!c.Awake)
        {
            c.Awake = true;
            Send(c, "Awake");
        }
        if (!c.Enabled || c.OnEnableCalled) return;
        c.OnEnableCalled = true;
        Send(c, "OnEnable");
        if (!c.Started) PendingStart.Add(c);
    }

    internal static void Disable(NComponent c)
    {
        if (!c.OnEnableCalled) return;
        c.OnEnableCalled = false;
        Send(c, "OnDisable");
    }

    internal static void Deactivate(NGameObject g)
    {
        foreach (var c in g.Components.ToArray()) Disable(c);
        Coroutines.RemoveAll(r => r.Owner.Go == g);
        foreach (var c in g.Transform.Children.ToArray())
            if (c.Go.ActiveSelf) Deactivate(c.Go);
    }

    internal static void SetActive(NGameObject g, bool value)
    {
        if (g.ActiveSelf == value) return;
        if (!g.Live)
        {
            g.ActiveSelf = value;
            return;
        }
        bool was = g.ActiveInHierarchy;
        g.ActiveSelf = value;
        bool now = g.ActiveInHierarchy;
        if (!was && now) Activate(g);
        else if (was && !now) Deactivate(g);
    }

    internal static void SetEnabled(NComponent c, bool value)
    {
        if (c.Enabled == value) return;
        c.Enabled = value;
        if (!c.Go.Live || !c.Go.ActiveInHierarchy) return;
        if (value) Enable(c);
        else Disable(c);
    }

    internal static Coroutine StartCoroutine(NComponent owner, IEnumerator routine)
    {
        if (Step(routine)) Coroutines.Add((owner, routine));
        var handle = (Coroutine)System.Runtime.CompilerServices.RuntimeHelpers.GetUninitializedObject(typeof(Coroutine));
        GC.SuppressFinalize(handle);
        return handle;
    }

    static bool Step(IEnumerator routine)
    {
        if (!routine.MoveNext()) return false;
        if (routine.Current is not null) throw new NotSupportedException("coroutine yields " + routine.Current.GetType().Name + ": only `yield return null` is modelled");
        return true;
    }

    /// One player-loop frame, as far as the UI sees it: Start, coroutines waiting on `yield return null`, LateUpdate, the canvas update.
    public static void Frame()
    {
        var starts = PendingStart.ToArray();
        PendingStart.Clear();
        foreach (var c in starts)
        {
            if (c.Started || !c.OnEnableCalled) continue;
            c.Started = true;
            Send(c, "Start");
        }
        var routines = Coroutines.ToArray();
        Coroutines.Clear();
        foreach (var r in routines)
        {
            try
            {
                if (Step(r.Routine)) Coroutines.Add(r);
            }
            catch (Exception e) when (e is not NotSupportedException)
            {
                Log.Add("coroutine: " + e.GetType().Name);
            }
        }
        var late = new List<NComponent>();
        foreach (var g in Created.Where(g => g.Transform.Parent is null)) Collect(g, late);
        foreach (var c in late)
            if (c.OnEnableCalled && c.Started) Send(c, "LateUpdate");
        Canvas.ForceUpdateCanvases();
    }

    /// Pre-order, components in order: the order LateUpdate goes out in.
    static void Collect(NGameObject g, List<NComponent> into)
    {
        into.AddRange(g.Components);
        foreach (var c in g.Transform.Children) Collect(c.Go, into);
    }

    /// Unity logs and swallows an exception thrown by a message; so does this, into Log.
    internal static void Send(NComponent c, string name)
    {
        if (c.Managed is not MonoBehaviour) return;
        var type = c.Managed.GetType();
        if (!Messages.TryGetValue((type, name), out var m))
        {
            for (var t = type; t is not null && m is null; t = t.BaseType) m = t.GetMethod(name, Declared, Type.EmptyTypes);
            Messages[(type, name)] = m;
        }
        if (m is null) return;
        try
        {
            m.Invoke(c.Managed, null);
        }
        catch (TargetInvocationException e) when (e.InnerException is not (NotSupportedException or MissingMethodException or TypeLoadException))
        {
            Log.Add($"{type.Name}.{name}: {e.InnerException?.GetType().Name}: {e.InnerException?.Message}");
        }
    }
}
