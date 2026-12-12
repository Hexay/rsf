namespace UiNative;

/// <summary>
/// A live hierarchy changing shape: sibling order and re-parenting, and who hears about it. OUR model
/// (docs/client/UI-PORT.md § Native model); rsf-ugui/src/hierarchy.rs mirrors it.
/// </summary>
public static class Hierarchy
{
    /// The index is clamped; a move that changes nothing sends nothing.
    public static void SetSiblingIndex(NTransform t, int index)
    {
        if (t.Parent is not { } p) return;
        int old = p.Children.IndexOf(t);
        index = Math.Clamp(index, 0, p.Children.Count - 1);
        if (index == old) return;
        p.Children.RemoveAt(old);
        p.Children.Insert(index, t);
        Notify(p, "OnTransformChildrenChanged");
    }

    /// The moved subtree hears OnBeforeTransformParentChanged, then (after any activation change)
    /// OnTransformParentChanged; the old parent, then the new one, OnTransformChildrenChanged; the rect follows last.
    public static void SetParent(NTransform t, NTransform parent)
    {
        if (t.Parent == parent) return;
        for (var a = parent; a is not null; a = a.Parent)
            if (a == t) return;
        bool was = t.Go.ActiveInHierarchy;
        if (t.Go.Live) Broadcast(t, "OnBeforeTransformParentChanged");
        var old = t.Parent;
        old?.Children.Remove(t);
        t.Parent = parent;
        parent?.Children.Add(t);
        if (t.Go.Live)
        {
            bool now = t.Go.ActiveInHierarchy;
            if (was && !now) World.Deactivate(t.Go);
            else if (!was && now) World.Activate(t.Go);
            Broadcast(t, "OnTransformParentChanged");
            if (old is not null) Notify(old, "OnTransformChildrenChanged");
            if (parent is not null) Notify(parent, "OnTransformChildrenChanged");
        }
        RectModel.Update(t);
    }

    static void Notify(NTransform t, string message)
    {
        if (!t.Go.Live || !t.Go.ActiveInHierarchy) return;
        foreach (var c in t.Go.Components.ToArray())
            if (c.Awake) World.Send(c, message);
    }

    static void Broadcast(NTransform t, string message)
    {
        Notify(t, message);
        foreach (var c in t.Children.ToArray()) Broadcast(c, message);
    }
}
