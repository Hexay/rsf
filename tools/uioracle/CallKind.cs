using System.Reflection;
using System.Text.Json;
using System.Text.Json.Nodes;
using UnityEngine;
using UnityEngine.UI;

namespace UiOracle;

/// <summary>
/// Static methods called directly: `pre.calls` = [{m, a: floats, i: ints}], one record per call (the result
/// and every ref argument written, as hex floats). No scene, no frame.
/// </summary>
internal sealed class CallKind : IKind
{
    const BindingFlags Statics = BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    public JsonArray Run(JsonElement scenario)
    {
        var pass = new JsonArray();
        foreach (var call in scenario.GetProperty("pre").GetProperty("calls").EnumerateArray())
        {
            int[] ints = call.TryGetProperty("i", out var i) ? [.. i.EnumerateArray().Select(e => e.GetInt32())] : [];
            pass.Add(Call(call.GetProperty("m").GetString()!, [.. call.GetProperty("a").EnumerateArray().Select(Floats.Decode)], ints));
        }
        return [pass];
    }

    static object Scroll(string method, object[] args)
    {
        try
        {
            return typeof(ScrollRect).GetMethod(method, Statics)!.Invoke(null, args)!;
        }
        catch (TargetInvocationException e) when (e.InnerException is not null)
        {
            throw e.InnerException;
        }
    }

    static string Hex(params float[] values) => string.Concat(values.Select(Floats.Hex));

    static string Hex(Vector3 v) => Hex(v.x, v.y, v.z);

    static string Call(string m, float[] a, int[] i)
    {
        Vector3 V(int at) => new(a[at], a[at + 1], a[at + 2]);
        switch (m)
        {
            case "offset":
            {
                object movement = Enum.ToObject(typeof(ScrollRect).GetNestedType("MovementType")!, i[2]);
                var o = (Vector2)Scroll("InternalCalculateOffset", [new Bounds(V(0), V(3)), new Bounds(V(6), V(9)), i[0] != 0, i[1] != 0, movement, new Vector2(a[12], a[13])]);
                return Hex(o.x, o.y);
            }
            case "adjust":
            {
                object[] args = [new Bounds(V(0), V(3)), new Vector2(a[6], a[7]), V(8), V(11)];
                Scroll("AdjustBounds", args);
                return Hex((Vector3)args[2]) + Hex((Vector3)args[3]);
            }
            case "bounds":
            {
                var matrix = new Matrix4x4();
                for (int k = 0; k < 16; k++) matrix[k] = a[12 + k];
                var b = (Bounds)Scroll("InternalGetBounds", [new[] { V(0), V(3), V(6), V(9) }, matrix]);
                return Hex(b.center) + Hex(b.extents);
            }
            case "rubber":
                return Hex((float)Scroll("RubberDelta", [a[0], a[1]]));
            case "damp":
            {
                float velocity = a[2];
                float o = Mathf.SmoothDamp(a[0], a[1], ref velocity, a[3], a[4], a[5]);
                return Hex(o, velocity);
            }
            default:
                throw new ArgumentException("no call " + m);
        }
    }
}
