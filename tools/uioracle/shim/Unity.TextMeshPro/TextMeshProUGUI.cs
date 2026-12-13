using UnityEngine;
using UnityEngine.UI;

namespace TMPro;

public class TMP_FontAsset : ScriptableObject
{
    public float normalSpacingOffset;
}

/// <summary>
/// No text engine: a block of text `ShimTextWidth` wide on one line, `ShimLineHeight` per line, that
/// wraps into ceil(natural / available) lines. The Rust side's test measurer is the same formula.
/// The only hand-written stand-in left: it sits on the install's real Graphic with its canvas half switched off.
/// `text`, `color` and `margin` keep TMP's own guards (an equal value is not stored) and report every call to `ShimTrace`.
/// </summary>
public abstract class TMP_Text : Graphic
{
    public float ShimTextWidth;

    public float ShimLineHeight;

    public float ShimSpacingOffset;

    /// (text component, member, value) per setter call, stored or not.
    public static System.Action<TMP_Text, string, object> ShimTrace;

    protected TMP_FontAsset m_currentFontAsset;

    protected Vector4 m_margin;

    string m_text = "";

    Color m_fontColor = Color.white;

    public TMP_FontAsset font
    {
        get
        {
            if (m_currentFontAsset == null)
            {
                m_currentFontAsset = ScriptableObject.CreateInstance<TMP_FontAsset>();
                m_currentFontAsset.normalSpacingOffset = ShimSpacingOffset;
            }
            return m_currentFontAsset;
        }
    }

    public string text
    {
        get => m_text;
        set
        {
            ShimTrace?.Invoke(this, "text", value);
            m_text = value;
        }
    }

    public override Color color
    {
        get => m_fontColor;
        set
        {
            ShimTrace?.Invoke(this, "color", value);
            if (m_fontColor == value) return;
            m_fontColor = value;
        }
    }

    public Vector4 margin
    {
        get => m_margin;
        set
        {
            ShimTrace?.Invoke(this, "margin", value);
            if (m_margin == value) return;
            m_margin = value;
        }
    }

    public TMP_TextInfo textInfo => null;

    public bool havePropertiesChanged { get; set; }

    public virtual Mesh mesh => null;

    public float minHeight => 0f;

    public float preferredHeight => ShimLineHeight;

    public float flexibleHeight => -1f;

    public int layoutPriority => 0;

    public Vector2 GetPreferredValues(float width, float height)
    {
        float w = Mathf.Min(ShimTextWidth, width);
        float lines = w > 0f ? Mathf.Ceil(ShimTextWidth / w) : 1f;
        return new Vector2(w, lines * ShimLineHeight);
    }

    public Vector2 GetPreferredValues(string text, float width, float height) => GetPreferredValues(width, height);

    protected override void OnEnable() { }

    protected override void OnDisable() { }

    protected override void OnRectTransformDimensionsChange() { }

    public override void SetLayoutDirty() { }
}

// Named by FlexGraphicTransform's text path, which a text without `textInfo` never takes.
public struct TMP_MeshInfo
{
    public Mesh mesh;

    public Vector3[] vertices;

    public Vector3[] normals;

    public Vector4[] tangents;

    public Vector4[] uvs0;

    public Vector2[] uvs2;

    public Color32[] colors32;

    public int[] triangles;
}

public class TMP_TextInfo
{
    public TMP_MeshInfo[] meshInfo;
}

public class TMP_SubMeshUI : MaskableGraphic
{
    public Mesh mesh => null;
}

public class FastAction<A>
{
    public void Add(System.Action<A> rhs) { }
}

public static class TMPro_EventManager
{
    public static readonly FastAction<Object> TEXT_CHANGED_EVENT = new FastAction<Object>();
}

/// Named by RustSlider's code; no scenario builds one.
public class TMP_InputField : Selectable
{
    public TMP_Text textComponent => null;
}

public class TextMeshProUGUI : TMP_Text
{
    protected override void Awake() { }

    public override void Rebuild(CanvasUpdate update) { }

    public void CalculateLayoutInputHorizontal() { }

    public void CalculateLayoutInputVertical() { }
}
