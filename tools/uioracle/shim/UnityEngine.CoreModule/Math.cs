namespace UnityEngine;

public struct Vector2
{
    public float x;
    public float y;

    public Vector2(float x, float y)
    {
        this.x = x;
        this.y = y;
    }
}

public struct Vector3
{
    public float x;
    public float y;
    public float z;

    public Vector3(float x, float y, float z)
    {
        this.x = x;
        this.y = y;
        this.z = z;
    }
}

public struct Quaternion
{
    public float x;
    public float y;
    public float z;
    public float w;

    public static Quaternion identity => new Quaternion { w = 1f };
}

public struct Rect
{
    public float x { get; set; }

    public float y { get; set; }

    public float width { get; set; }

    public float height { get; set; }
}

/// <summary>Single-precision like Unity's; `uioracle mathcheck` compares it with the install's Mathf.</summary>
public static class Mathf
{
    public static float Clamp(float value, float min, float max)
    {
        if (value < min) value = min;
        else if (value > max) value = max;
        return value;
    }

    public static float Max(float a, float b) => a > b ? a : b;

    public static float Min(float a, float b) => a < b ? a : b;

    public static int Max(int a, int b) => a > b ? a : b;

    public static int Min(int a, int b) => a < b ? a : b;

    public static float Ceil(float f) => (float)Math.Ceiling((double)f);

    public static int FloorToInt(float f) => (int)Math.Floor((double)f);
}
