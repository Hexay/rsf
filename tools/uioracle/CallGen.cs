using System.Text.Json.Nodes;

namespace UiOracle;

/// <summary>ScrollRect's static bounds / offset math and Mathf.SmoothDamp, around their thresholds (0.001 offsets, view ≷ content).</summary>
internal static class CallGen
{
    public static JsonObject Scenario(Rng r, string src)
    {
        var calls = new JsonArray();
        for (int n = r.Int(4, 10); n > 0; n--)
        {
            calls.Add(r.Int(0, 9) switch
            {
                < 3 => Offset(r),
                < 5 => Adjust(r),
                < 6 => Bounds(r),
                6 => Call("rubber", [Odd(r, r.Pick(Near(r), Near(r), Near(r), -0f)), Odd(r, r.Pick(0f, 100f, 600f, Size(r), -Size(r)))]),
                _ => Damp(r),
            });
        }
        return new JsonObject { ["fn"] = "ScrollRect.InternalCalculateOffset", ["src"] = src, ["pre"] = new JsonObject { ["calls"] = calls }, ["steps"] = new JsonArray() };
    }

    static JsonObject Call(string m, float[] a, int[]? i = null)
    {
        var call = new JsonObject { ["m"] = m, ["a"] = new JsonArray([.. a.Select(Floats.Encode)]) };
        if (i is not null) call["i"] = new JsonArray([.. i.Select(v => (JsonNode)v)]);
        return call;
    }

    static float Position(Rng r) => r.Pick(0f, 0f, (float)r.Int(-500, 500), (float)(r.Unit() * 1000 - 500));

    static float Size(Rng r) => r.Pick(0f, 100f, 400f, (float)r.Int(0, 800), (float)(r.Unit() * 800));

    /// A distance on either side of the 0.001 thresholds, or a real one.
    static float Near(Rng r) => r.Pick(0f, 0f, 0.001f, -0.001f, 0.0005f, -0.0005f, 0.002f, -0.002f, 0.0010001f, -0.0010001f, (float)(r.Unit() * 600 - 300), (float)(r.Unit() * 600 - 300));

    static float Odd(Rng r, float v) => r.Chance(0.03) ? r.Pick(float.NaN, float.PositiveInfinity, float.NegativeInfinity, -0f, 1e30f) : v;

    /// View centre and size, then a content rect placed against its edges; z stays 0 as a RectTransform's does.
    static float[] ViewAndContent(Rng r)
    {
        float[] a = new float[12];
        for (int axis = 0; axis < 2; axis++)
        {
            // Zero rects at the origin keep a Near distance exact, so a threshold is met with equality.
            bool exact = r.Chance(0.25);
            float centre = exact ? 0f : Position(r), size = exact ? 0f : Size(r);
            float content = r.Pick(size, size, size * 2, size * 0.5f, size + Near(r), Size(r));
            float edge = r.Pick(0f, 0.5f, -0.5f, 0.5f, -0.5f, (float)(r.Unit() - 0.5));
            a[axis] = Odd(r, centre);
            a[3 + axis] = Odd(r, size);
            a[6 + axis] = Odd(r, centre + (content - size) * edge + Near(r));
            a[9 + axis] = Odd(r, content);
        }
        return a;
    }

    static JsonObject Offset(Rng r) =>
        Call("offset", [.. ViewAndContent(r), r.Chance(0.5) ? 0f : Odd(r, Near(r)), r.Chance(0.5) ? 0f : Odd(r, Near(r))],[r.Chance(0.8) ? 1 : 0, r.Chance(0.8) ? 1 : 0, r.Pick(0, 1, 1, 2, 2)]);

    static JsonObject Adjust(Rng r)
    {
        float[] v = ViewAndContent(r);
        float Pivot() => Odd(r, r.Pick(0.5f, 0f, 1f, 0f, 1f, (float)r.Unit(), 1.5f));
        return Call("adjust", [.. v[..6], Pivot(), Pivot(), v[9], v[10], Odd(r, 0f), v[6], v[7], Odd(r, 0f)]);
    }

    static JsonObject Bounds(Rng r)
    {
        float x0 = Odd(r, Position(r)), y0 = Odd(r, Position(r)), x1 = Odd(r, x0 + r.Pick(Size(r), -Size(r), Size(r))), y1 = Odd(r, y0 + r.Pick(Size(r), -Size(r), Size(r)));
        float z = r.Pick(0f, 0f, 0f, Position(r));
        float[] m = new float[16];
        if (r.Chance(0.1))
        {
            for (int k = 0; k < 16; k++) m[k] = Odd(r, (float)(r.Unit() * 4 - 2));
        }
        else
        {
            m[0] = r.Pick(1f, 1f, 1f, 2f, 0.5f, -1f, (float)(r.Unit() * 3));
            m[5] = r.Pick(1f, 1f, 1f, 2f, 0.5f, -1f, (float)(r.Unit() * 3));
            m[10] = m[15] = 1f;
            m[12] = Odd(r, Position(r));
            m[13] = Odd(r, Position(r));
            m[14] = r.Pick(0f, 0f, Position(r));
        }
        return Call("bounds", [x0, y0, z, x0, y1, z, x1, y1, z, x1, y0, z, .. m]);
    }

    static JsonObject Damp(Rng r)
    {
        float current = Odd(r, Position(r));
        float target = Odd(r, current + r.Pick(Near(r), Near(r), 0f));
        float velocity = Odd(r, r.Pick(0f, 0f, (float)(r.Unit() * 4000 - 2000), (float)(r.Unit() * 2 - 1)));
        float smoothTime = Odd(r, r.Pick(0.1f, 0.1f, 0.3f, 0.3f, 0f, 0.00005f, -1f, float.NaN, (float)r.Unit(), (float)r.Unit()));
        float maxSpeed = r.Pick(float.PositiveInfinity, float.PositiveInfinity, float.PositiveInfinity, 10f, 1000f, 0f, (float)(r.Unit() * 500));
        float deltaTime = Odd(r, r.Pick(1f / 60f, 1f / 60f, 1f / 144f, 0.1f, 0f, 1e-7f, (float)(r.Unit() * 0.05), 1f));
        return Call("damp", [current, target, velocity, smoothTime, maxSpeed, deltaTime]);
    }
}
