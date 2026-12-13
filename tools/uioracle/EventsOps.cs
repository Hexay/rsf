using System.Text.Json;
using UiNative;
using UnityEngine;
using UnityEngine.EventSystems;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// The `events` kind's ops and its event log. Log entries: `s<node>@<selected>` / `d<node>@<selected>` a SelectProbe's select /
/// deselect and the current selection it saw, `g` an error the EventSystem logged (selection guard, unknown `current`), `x0|1` an Execute's
/// result, `u<node>` an ExecuteHierarchy's, `f<node>` a FindSelectable* result, `c<node>` a Button click,
/// `t` / `v` / `r<node>=…` a Toggle / Slider or Scrollbar / ScrollRect onValueChanged.
/// </summary>
internal static class EventsOps
{
    internal static readonly List<string> Log = [];

    static Scene _scene = null!;

    internal static int Node(GameObject? go) => go == null ? -1 : _scene.Objects.IndexOf(go);

    internal static string Hex(Vector2 v) => Floats.Hex(v.x) + Floats.Hex(v.y);

    internal static void Begin(Scene scene)
    {
        _scene = scene;
        Log.Clear();
        for (int n = 0; n < scene.Components.Count; n++)
        {
            int node = n;
            foreach (var c in scene.Components[n])
            {
                switch (c)
                {
                    case Button b: b.onClick.AddListener(() => Log.Add($"c{node}")); break;
                    case Toggle t: t.onValueChanged.AddListener(v => Log.Add($"t{node}={(v ? 1 : 0)}")); break;
                    case Slider s: s.onValueChanged.AddListener(v => Log.Add($"v{node}={Floats.Hex(v)}")); break;
                    case Scrollbar s: s.onValueChanged.AddListener(v => Log.Add($"v{node}={Floats.Hex(v)}")); break;
                    case ScrollRect s: s.onValueChanged.AddListener(v => Log.Add($"r{node}={Hex(v)}")); break;
                }
            }
        }
    }

    /// ScrollRect's static tuning: `pre.statics`, else the initializers.
    internal static void Tune(JsonElement pre)
    {
        foreach (var (name, initial) in new[] { ("GlobalSensitivity", 1f), ("ScrollSpeed", 150f), ("ScrollDecay", 0.0001f), ("ScrollMaxVelocity", 8000f) })
        {
            float value = pre.TryGetProperty("statics", out var statics) && statics.TryGetProperty(name, out var v) ? Floats.Decode(v) : initial;
            typeof(ScrollRect).GetField(name)!.SetValue(null, value);
        }
    }

    /// An error the call logs becomes a `g` entry in place of a dropped scenario.
    internal static void Guarded(Action call)
    {
        int before = World.Log.Count;
        call();
        for (int i = World.Log.Count - 1; i >= before; i--)
        {
            if (World.Log[i] != "log: Error") continue;
            World.Log.RemoveAt(i);
            Log.Add("g");
        }
    }

    internal static void Op(Scene scene, int node, int comp, string member, JsonElement arg)
    {
        if (comp >= 0)
        {
            Guarded(() => Member(scene, scene.Components[node][comp], member, arg));
            return;
        }
        var system = EventSystem.current;
        GameObject? go = node == -2 ? (system != null ? system.currentSelectedGameObject : null) : node >= 0 ? scene.Objects[node] : null;
        if (member == "select")
        {
            if (system != null) Guarded(() => system.SetSelectedGameObject(go));
            return;
        }
        string handler = member[(member.IndexOf(':') + 1)..];
        // A move may name the EventSystem its data is made on (a third element): not always the current one.
        var on = handler == "move" && arg.GetArrayLength() > 2 ? scene.Components[arg[2].GetInt32()].OfType<EventSystem>().First() : system;
        var data = Data(on, handler, arg);
        Guarded(() => Send(go, data, handler, member.StartsWith("up:")));
    }

    static void Member(Scene scene, Component c, string member, JsonElement arg)
    {
        switch (member)
        {
            case "Select": ((Selectable)c).Select(); break;
            case "current": EventSystem.current = (EventSystem)c; break;
            case "FindSelectable": Found(((Selectable)c).FindSelectable(new Vector3(Floats.Decode(arg[0]), Floats.Decode(arg[1]), Floats.Decode(arg[2])))); break;
            case "FindSelectableOnLeft": Found(((Selectable)c).FindSelectableOnLeft()); break;
            case "FindSelectableOnRight": Found(((Selectable)c).FindSelectableOnRight()); break;
            case "FindSelectableOnUp": Found(((Selectable)c).FindSelectableOnUp()); break;
            case "FindSelectableOnDown": Found(((Selectable)c).FindSelectableOnDown()); break;
            default: ControlKind.Op(scene, c, member, arg); break;
        }
    }

    static void Found(Selectable? s) => Log.Add($"f{Node(s != null ? s.gameObject : null)}");

    /// The event data an input module would hand the handler: camera-less (no raycaster module), on the current EventSystem.
    static BaseEventData Data(EventSystem system, string handler, JsonElement arg)
    {
        switch (handler)
        {
            case "select" or "deselect" or "submit" or "cancel" or "updateSelected":
                return new BaseEventData(system);
            case "move":
                return new AxisEventData(system) { moveDir = (MoveDirection)arg[0].GetInt32(), moveVector = Scene.Vec(arg[1]) };
        }
        var data = new PointerEventData(system);
        if (arg.ValueKind == JsonValueKind.Number)
        {
            data.button = (PointerEventData.InputButton)arg.GetInt32();
            return data;
        }
        var press = new RaycastResult();
        foreach (var p in arg.EnumerateObject())
        {
            switch (p.Name)
            {
                case "b": data.button = (PointerEventData.InputButton)p.Value.GetInt32(); break;
                case "pos": data.position = Scene.Vec(p.Value); break;
                case "delta": data.delta = Scene.Vec(p.Value); break;
                case "scroll": data.scrollDelta = Scene.Vec(p.Value); break;
                case "display": data.displayIndex = p.Value.GetInt32(); break;
                case "press": press.screenPosition = Scene.Vec(p.Value); break;
                case "pressDisplay": press.displayIndex = p.Value.GetInt32(); break;
                default: throw new ArgumentException("event data " + p.Name);
            }
        }
        data.pointerPressRaycast = press;
        return data;
    }

    static void Send(GameObject? go, BaseEventData data, string handler, bool up)
    {
        void Run<T>(ExecuteEvents.EventFunction<T> function) where T : IEventSystemHandler =>
            Log.Add(up ? $"u{Node(ExecuteEvents.ExecuteHierarchy(go, data, function))}" : $"x{(ExecuteEvents.Execute(go, data, function) ? 1 : 0)}");
        switch (handler)
        {
            case "pointerEnter": Run(ExecuteEvents.pointerEnterHandler); break;
            case "pointerExit": Run(ExecuteEvents.pointerExitHandler); break;
            case "pointerDown": Run(ExecuteEvents.pointerDownHandler); break;
            case "pointerUp": Run(ExecuteEvents.pointerUpHandler); break;
            case "pointerClick": Run(ExecuteEvents.pointerClickHandler); break;
            case "initializePotentialDrag": Run(ExecuteEvents.initializePotentialDrag); break;
            case "beginDrag": Run(ExecuteEvents.beginDragHandler); break;
            case "drag": Run(ExecuteEvents.dragHandler); break;
            case "endDrag": Run(ExecuteEvents.endDragHandler); break;
            case "scroll": Run(ExecuteEvents.scrollHandler); break;
            case "select": Run(ExecuteEvents.selectHandler); break;
            case "deselect": Run(ExecuteEvents.deselectHandler); break;
            case "move": Run(ExecuteEvents.moveHandler); break;
            case "submit": Run(ExecuteEvents.submitHandler); break;
            case "cancel": Run(ExecuteEvents.cancelHandler); break;
            default: throw new ArgumentException("no handler " + handler);
        }
    }
}
