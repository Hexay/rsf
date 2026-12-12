using System.Reflection;

namespace UnityEngine;

public class Object
{
    public string name = "";

    public static bool operator ==(Object a, Object b) => ReferenceEquals(a, b);

    public static bool operator !=(Object a, Object b) => !ReferenceEquals(a, b);

    public static implicit operator bool(Object o) => o is not null;
}

public sealed class GameObject : Object
{
    public readonly List<Component> Components = new();

    public bool activeSelf = true;

    public RectTransform transform { get; }

    public GameObject()
    {
        transform = new RectTransform { gameObject = this };
        Components.Add(transform);
    }

    public bool activeInHierarchy
    {
        get
        {
            for (Transform t = transform; t is not null; t = t.parent)
                if (!t.gameObject.activeSelf) return false;
            return true;
        }
    }

    public Component AddComponent(Type type)
    {
        var c = (Component)Activator.CreateInstance(type, nonPublic: true)!;
        c.gameObject = this;
        Components.Add(c);
        return c;
    }

    public bool TryGetComponent<T>(out T component)
    {
        foreach (var c in Components)
        {
            if (c is T t)
            {
                component = t;
                return true;
            }
        }
        component = default;
        return false;
    }
}

public class Component : Object
{
    public GameObject gameObject { get; internal set; }

    public Transform transform => gameObject.transform;

    public bool TryGetComponent<T>(out T component) => gameObject.TryGetComponent(out component);
}

public class Behaviour : Component
{
    public bool enabled = true;

    public bool isActiveAndEnabled => enabled && gameObject.activeInHierarchy;
}

public class MonoBehaviour : Behaviour
{
}

public class Transform : Component
{
    readonly List<Transform> _children = new();

    public Transform parent { get; private set; }

    public int childCount => _children.Count;

    public Vector3 localScale { get; set; } = new Vector3(1f, 1f, 1f);

    public Quaternion localRotation { get; set; } = Quaternion.identity;

    public Transform GetChild(int index) => _children[index];

    public void SetParent(Transform p)
    {
        parent?._children.Remove(this);
        parent = p;
        p?._children.Add(this);
    }
}

/// <summary>The stand-in for Unity's native RectTransform: this model is ours, not the oracle's (research/client/exp-ui-transpile.md § Shim).</summary>
public sealed class RectTransform : Transform
{
    public enum Axis
    {
        Horizontal,
        Vertical,
    }

    public Vector2 anchorMin { get; set; } = new Vector2(0.5f, 0.5f);

    public Vector2 anchorMax { get; set; } = new Vector2(0.5f, 0.5f);

    public Vector2 pivot { get; set; } = new Vector2(0.5f, 0.5f);

    public Vector2 sizeDelta { get; set; } = new Vector2(100f, 100f);

    public Vector2 anchoredPosition { get; set; }

    Vector2 ParentSize()
    {
        if (parent is not RectTransform p) return default;
        var r = p.rect;
        return new Vector2(r.width, r.height);
    }

    public Rect rect
    {
        get
        {
            var ps = ParentSize();
            float w = sizeDelta.x + ps.x * (anchorMax.x - anchorMin.x);
            float h = sizeDelta.y + ps.y * (anchorMax.y - anchorMin.y);
            return new Rect { x = (0f - pivot.x) * w, y = (0f - pivot.y) * h, width = w, height = h };
        }
    }

    public void SetSizeWithCurrentAnchors(Axis axis, float size)
    {
        var ps = ParentSize();
        var sd = sizeDelta;
        if (axis == Axis.Horizontal) sd.x = size - ps.x * (anchorMax.x - anchorMin.x);
        else sd.y = size - ps.y * (anchorMax.y - anchorMin.y);
        sizeDelta = sd;
    }
}

public static class Debug
{
    public static void LogWarning(object message) => Console.Error.WriteLine("warning: " + message);

    public static void LogWarning(object message, Object context) => LogWarning(message);
}

/// <summary>What the player loop does to a freshly loaded hierarchy: OnEnable, parents first.</summary>
public static class ShimRuntime
{
    public static void Activate(GameObject root)
    {
        if (!root.activeInHierarchy) return;
        foreach (var c in root.Components.ToArray())
        {
            if (c is Behaviour { enabled: true }) Message(c, "OnEnable");
        }
        for (int i = 0; i < root.transform.childCount; i++) Activate(root.transform.GetChild(i).gameObject);
    }

    static void Message(Component c, string name)
    {
        for (var t = c.GetType(); t is not null; t = t.BaseType)
        {
            var m = t.GetMethod(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly, Type.EmptyTypes);
            if (m is null) continue;
            m.Invoke(c, null);
            return;
        }
    }
}
