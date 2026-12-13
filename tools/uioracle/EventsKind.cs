using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using UiNative;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// Scripted input events through the DLL's own EventSystem and ExecuteEvents: no input module runs, an op
/// builds the event data an input module would (on `EventSystem.current`) and sends it. A step sets `dt`,
/// applies the uGUI step and its `ops`, then runs one frame. Ops are `[node, component, member, arg]`;
/// component -1 addresses the GameObject (node -1 = none, -2 = the current selection): `select`,
/// `exec:<handler>` (ExecuteEvents.Execute), `up:<handler>` (ExecuteHierarchy). A pass records the node rects,
/// one state per Graphic / Selectable / ScrollRect / EventSystem, `Selectable.allSelectablesArray` as node
/// indices, then the events raised in order (EventsOps.Log).
/// </summary>
internal sealed class EventsKind : IKind
{
    const BindingFlags Any = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    internal static Type Type(string name) => name switch
    {
        "Canvas" or "CanvasGroup" => typeof(Canvas).Assembly.GetType("UnityEngine." + name, throwOnError: true)!,
        "EventSystem" => typeof(EventSystem),
        "SelectProbe" => typeof(SelectProbe),
        _ => ControlKind.Type(name),
    };

    public JsonArray Run(JsonElement scenario)
    {
        var pre = scenario.GetProperty("pre");
        EventsOps.Tune(pre);
        var scene = Scene.Build(pre.GetProperty("nodes"), Type);
        // UI Toolkit interop off (§ Native model): the bridge would track panels through UIElements' natives.
        foreach (var system in scene.Components.SelectMany(list => list).OfType<EventSystem>())
        {
            object bridge = Scene.Field(typeof(EventSystem), "m_UIToolkitInterop")!.GetValue(system)!;
            Scene.Field(bridge.GetType(), "m_OverrideUIToolkitEvents")!.SetValue(bridge, false);
        }
        EventsOps.Begin(scene);
        World.UnscaledDeltaTime = Floats.Decode(pre.GetProperty("dt"));
        scene.Activate();
        var post = new JsonArray { Pass(scene) };
        foreach (var step in scenario.GetProperty("steps").EnumerateArray())
        {
            World.UnscaledDeltaTime = Floats.Decode(step.GetProperty("dt"));
            UguiKind.Apply(scene, step);
            if (step.TryGetProperty("ops", out var ops))
            {
                foreach (var op in ops.EnumerateArray()) EventsOps.Op(scene, op[0].GetInt32(), op[1].GetInt32(), op[2].GetString()!, op[3]);
            }
            post.Add(Pass(scene));
        }
        return post;
    }

    static JsonArray Pass(Scene scene)
    {
        var pass = UguiKind.Pass(scene);
        foreach (var c in scene.Components.SelectMany(list => list))
        {
            if (State(scene, c) is { } state) pass.Add(state);
        }
        pass.Add(string.Join(",", Selectable.allSelectablesArray.Select(s => scene.Objects.IndexOf(s.gameObject))));
        pass.Add(string.Join(",", EventsOps.Log));
        EventsOps.Log.Clear();
        return pass;
    }

    static T Private<T>(object target, Type type, string member) =>
        (T)(type.GetProperty(member, Any)?.GetValue(target) ?? Scene.Field(type, member)!.GetValue(target))!;

    static string? State(Scene scene, Component c)
    {
        var b = new StringBuilder();
        switch (c)
        {
            case Graphic g:
                var color = g.canvasRenderer.GetColor();
                return Floats.Hex(color.r) + Floats.Hex(color.g) + Floats.Hex(color.b) + Floats.Hex(color.a);
            case Selectable s:
                foreach (string flag in new[] { "isPointerInside", "isPointerDown", "hasSelection", "m_GroupsAllowInteraction" }) b.Append(Private<bool>(s, typeof(Selectable), flag) ? '1' : '0');
                b.Append(s.IsInteractable() ? '1' : '0').Append(Private<int>(s, typeof(Selectable), "currentSelectionState"));
                if (s is Toggle toggle) b.Append(toggle.isOn ? '1' : '0');
                if (s is Slider slider) b.Append(Floats.Hex(Private<float>(slider, typeof(Slider), "m_Value"))).Append(EventsOps.Hex(Private<Vector2>(slider, typeof(Slider), "m_Offset")));
                if (s is Scrollbar bar)
                {
                    b.Append(Floats.Hex(Private<float>(bar, typeof(Scrollbar), "m_Value"))).Append(EventsOps.Hex(Private<Vector2>(bar, typeof(Scrollbar), "m_Offset")));
                    b.Append(Floats.Hex(Private<float>(bar, typeof(Scrollbar), "m_DragStartSize")));
                    b.Append(Private<bool>(bar, typeof(Scrollbar), "isPointerDownAndNotDragging") ? '1' : '0').Append(Private<bool>(bar, typeof(Scrollbar), "IsDragging") ? '1' : '0');
                }
                return b.ToString();
            case ScrollRect x:
                b.Append(EventsOps.Hex(x.velocity)).Append(EventsOps.Hex(Private<Vector2>(x, typeof(ScrollRect), "m_PointerStartLocalCursor")));
                b.Append(EventsOps.Hex(Private<Vector2>(x, typeof(ScrollRect), "m_ContentStartPosition"))).Append(EventsOps.Hex(Private<Vector2>(x, typeof(ScrollRect), "m_PrevPosition")));
                foreach (string flag in new[] { "m_Dragging", "m_Scrolling", "m_HasRebuiltLayout" }) b.Append(Private<bool>(x, typeof(ScrollRect), flag) ? '1' : '0');
                return b.ToString();
            case EventSystem e:
                return $"{scene.Objects.IndexOf(e.currentSelectedGameObject)}{(e.alreadySelecting ? '1' : '0')}{(EventSystem.current == e ? '1' : '0')}";
            default:
                return null;
        }
    }
}

/// <summary>
/// A script's ISelectHandler / IDeselectHandler: logs the call and the selection it sees, and can re-enter the selection from inside it
/// (1 = `Target.Select()`, 2 = `SetSelectedGameObject(Target's object)` on the current EventSystem).
/// </summary>
internal sealed class SelectProbe : MonoBehaviour, ISelectHandler, IDeselectHandler
{
    public int OnSelectDo;
    public int OnDeselectDo;
    public Selectable Target;

    public void OnSelect(BaseEventData eventData) => Handle('s', OnSelectDo);

    public void OnDeselect(BaseEventData eventData) => Handle('d', OnDeselectDo);

    void Handle(char what, int action)
    {
        var system = EventSystem.current;
        EventsOps.Log.Add($"{what}{EventsOps.Node(gameObject)}@{EventsOps.Node(system != null ? system.currentSelectedGameObject : null)}");
        if (action == 1 && Target != null) Target.Select();
        if (action == 2 && EventSystem.current != null) EventSystem.current.SetSelectedGameObject(Target != null ? Target.gameObject : null);
    }
}
