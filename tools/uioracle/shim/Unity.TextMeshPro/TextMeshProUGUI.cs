using UnityEngine;
using UnityEngine.UI;

namespace TMPro;

/// <summary>
/// No text engine: a block of text `ShimTextWidth` wide on one line, `ShimLineHeight` per line, that
/// wraps into ceil(natural / available) lines. The Rust side's test measurer is the same formula.
/// The only hand-written stand-in left: it sits on the install's real Graphic with its canvas half switched off.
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

    protected override void OnEnable() { }

    protected override void OnDisable() { }

    protected override void OnRectTransformDimensionsChange() { }

    public override void SetLayoutDirty() { }
}

public class TextMeshProUGUI : TMP_Text
{
}
