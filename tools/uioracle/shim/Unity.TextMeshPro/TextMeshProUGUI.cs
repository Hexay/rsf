using UnityEngine;
using UnityEngine.UI;

namespace TMPro;

/// <summary>
/// No text engine: a block of text `ShimTextWidth` wide on one line, `ShimLineHeight` per line, that
/// wraps into ceil(natural / available) lines. The Rust side's test measurer is the same formula.
/// </summary>
public abstract class TMP_Text : Graphic
{
    public float ShimTextWidth;

    public float ShimLineHeight;

    public Vector2 GetPreferredValues(float width, float height)
    {
        float w = Mathf.Min(ShimTextWidth, width);
        float lines = w > 0f ? Mathf.Ceil(ShimTextWidth / w) : 1f;
        return new Vector2(w, lines * ShimLineHeight);
    }
}

public class TextMeshProUGUI : TMP_Text
{
}
