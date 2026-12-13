using System.Collections;
using System.Runtime.CompilerServices;
using UnityEngine;

namespace UiNative;

/// <summary>
/// One method per modelled InternalCall, named `Namespace_Type__Method`; the overlay routes the original
/// extern to it (parameters of non-public types are dropped). `uioracle overlay` lists them.
/// </summary>
public static unsafe partial class Icalls
{
    public static Exception Missing(string icall) => new NotSupportedException("icall not modelled: " + icall);

    public static int UnityEngine_Object__GetOffsetOfInstanceIDInCPlusPlusObject() => 0;

    public static bool UnityEngine_Object__CurrentThreadIsMainThread() => true;

    public static void UnityEngine_DebugLogHandler__Internal_Log_Injected(LogType level, LogOption options, IntPtr obj) => World.Log.Add("log: " + level);

    public static void UnityEngine_DebugLogHandler__Internal_LogException_Injected(Exception ex, IntPtr obj) => World.Log.Add($"exception: {ex.GetType().Name}: {ex.Message}");

    public static bool UnityEngine_Application__get_isPlaying() => true;

    public static float UnityEngine_Time__get_unscaledDeltaTime() => World.UnscaledDeltaTime;

    public static void UnityEngine_Coroutine__ReleaseCoroutine(IntPtr ptr) { }

    public static void UnityEngine_Object__MarkDirty_Injected(IntPtr self) { }

    /// The instance's constructor registers it (ScriptableObject.CreateScriptableObject).
    public static IntPtr UnityEngine_ScriptableObject__CreateScriptableObjectInstanceFromType_Injected(Type type, bool applyDefaultsAndReset) =>
        World.HandleOf(World.Model((ScriptableObject)Activator.CreateInstance(type, nonPublic: true)));

    public static void UnityEngine_GameObject__Internal_CreateGameObject_Injected(GameObject self)
    {
        var g = World.Register(new NGameObject(), self);
        var t = World.Register(new NTransform { Go = g }, (RectTransform)RuntimeHelpers.GetUninitializedObject(typeof(RectTransform)));
        g.Transform = t;
        g.Components.Add(t);
        World.Created.Add(g);
        t.Rect = RectModel.Compute(t);
    }

    public static IntPtr UnityEngine_GameObject__get_transform_Injected(IntPtr self) => World.HandleOf(World.Get<NGameObject>(self).Transform);

    public static bool UnityEngine_GameObject__get_activeSelf_Injected(IntPtr self) => World.Get<NGameObject>(self).ActiveSelf;

    public static bool UnityEngine_GameObject__get_activeInHierarchy_Injected(IntPtr self) => World.Get<NGameObject>(self).ActiveInHierarchy;

    public static void UnityEngine_GameObject__SetActive_Injected(IntPtr self, bool value)
    {
        World.Trace?.Invoke(World.Get<NGameObject>(self).Managed, "active", value);
        World.SetActive(World.Get<NGameObject>(self), value);
    }

    public static IntPtr UnityEngine_GameObject__Internal_AddComponentWithType_Injected(IntPtr self, Type componentType)
    {
        var g = World.Get<NGameObject>(self);
        if (typeof(Transform).IsAssignableFrom(componentType)) return World.HandleOf(g.Transform);
        var managed = (Component)Activator.CreateInstance(componentType, nonPublic: true);
        var c = World.Register(managed switch { Canvas => new NCanvas(), CanvasGroup => new NCanvasGroup(), CanvasRenderer => new NCanvasRenderer(), _ => new NComponent() }, managed);
        c.Go = g;
        g.Components.Add(c);
        if (g.Live && g.ActiveInHierarchy) World.Enable(c);
        return World.HandleOf(c);
    }

    static NComponent Find(NGameObject g, Type type) => g.Components.FirstOrDefault(c => type.IsInstanceOfType(c.Managed));

    /// The caller passes the address one pointer past the result slot of its CastHelper&lt;T&gt;.
    static void WriteResult(IntPtr oneFurtherThanResultValue, NComponent c) =>
        Unsafe.AsRef<object>((void*)(oneFurtherThanResultValue - IntPtr.Size)) = c?.Managed;

    static void Fill(NGameObject g, Type type, object resultList)
    {
        var list = (IList)resultList;
        list.Clear();
        foreach (var c in g.Components.Where(c => type.IsInstanceOfType(c.Managed))) list.Add(c.Managed);
    }

    public static IntPtr UnityEngine_GameObject__GetComponent_Injected(IntPtr self, Type type) => World.HandleOf(Find(World.Get<NGameObject>(self), type));

    public static IntPtr UnityEngine_GameObject__TryGetComponentInternal_Injected(IntPtr self, Type type) => World.HandleOf(Find(World.Get<NGameObject>(self), type));

    public static void UnityEngine_GameObject__GetComponentFastPath_Injected(IntPtr self, Type type, IntPtr oneFurtherThanResultValue) =>
        WriteResult(oneFurtherThanResultValue, Find(World.Get<NGameObject>(self), type));

    public static void UnityEngine_GameObject__TryGetComponentFastPath_Injected(IntPtr self, Type type, IntPtr oneFurtherThanResultValue) =>
        WriteResult(oneFurtherThanResultValue, Find(World.Get<NGameObject>(self), type));

    /// Self first, then each ancestor; an inactive object is skipped unless asked for, a disabled component is not.
    public static IntPtr UnityEngine_GameObject__GetComponentInParent_Injected(IntPtr self, Type type, bool includeInactive)
    {
        for (var t = World.Get<NGameObject>(self).Transform; t is not null; t = t.Parent)
        {
            if (!includeInactive && !t.Go.ActiveInHierarchy) continue;
            if (Find(t.Go, type) is { } c) return World.HandleOf(c);
        }
        return IntPtr.Zero;
    }

    public static Array UnityEngine_GameObject__GetComponentsInternal_Injected(IntPtr self, Type type, bool useSearchTypeAsArrayReturnType, bool recursive, bool includeInactive, bool reverse, object resultList)
    {
        if (recursive && reverse && resultList is not null) return TmpWorld.FillFromParents(World.Get<NGameObject>(self), type, includeInactive, resultList);
        if (recursive && !reverse && resultList is not null) return Clips.FillFromChildren(World.Get<NGameObject>(self), type, includeInactive, resultList);
        if (recursive || resultList is null) throw Missing("GameObject.GetComponentsInternal(recursive or array form)");
        Fill(World.Get<NGameObject>(self), type, resultList);
        return null;
    }

    public static IntPtr UnityEngine_Component__get_transform_Injected(IntPtr self) => World.HandleOf(World.Get<NComponent>(self).Go.Transform);

    public static IntPtr UnityEngine_Component__get_gameObject_Injected(IntPtr self) => World.HandleOf(World.Get<NComponent>(self).Go);

    public static void UnityEngine_Component__GetComponentFastPath_Injected(IntPtr self, Type type, IntPtr oneFurtherThanResultValue) =>
        WriteResult(oneFurtherThanResultValue, Find(World.Get<NComponent>(self).Go, type));

    public static void UnityEngine_Component__GetComponentsForListInternal_Injected(IntPtr self, Type searchType, object resultList) =>
        Fill(World.Get<NComponent>(self).Go, searchType, resultList);

    public static bool UnityEngine_Behaviour__get_enabled_Injected(IntPtr self) => World.Get<NComponent>(self).Enabled;

    public static void UnityEngine_Behaviour__set_enabled_Injected(IntPtr self, bool value) => World.SetEnabled(World.Get<NComponent>(self), value);

    public static bool UnityEngine_Behaviour__get_isActiveAndEnabled_Injected(IntPtr self)
    {
        var c = World.Get<NComponent>(self);
        return c.Enabled && c.Go.ActiveInHierarchy;
    }

    public static bool UnityEngine_MonoBehaviour__IsObjectMonoBehaviour_Injected(IntPtr obj) => World.Get<NObj>(obj).Managed is MonoBehaviour;

    public static void UnityEngine_MonoBehaviour__StopCoroutineManaged_Injected(IntPtr self, IntPtr routine) => Routines.Stop(routine);

    public static Coroutine UnityEngine_MonoBehaviour__StartCoroutineManaged2_Injected(IntPtr self, IEnumerator enumerator) =>
        Routines.Start(World.Get<NComponent>(self), enumerator);
}
