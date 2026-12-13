//! Which component classes the engine-free crates hold (docs/client/UI-PORT.md § Coverage).

use crate::model::Port;

const UI: &[&str] = &[
    "Canvas",
    "CanvasGroup",
    "UnityEngine.UI.LayoutElement",
    "UnityEngine.UI.HorizontalLayoutGroup",
    "UnityEngine.UI.VerticalLayoutGroup",
    "UnityEngine.UI.GridLayoutGroup",
    "UnityEngine.UI.ContentSizeFitter",
    "UnityEngine.UI.AspectRatioFitter",
    "UnityEngine.UI.Slider",
    "UnityEngine.UI.Scrollbar",
    "UnityEngine.UI.Toggle",
    "UnityEngine.UI.ToggleGroup",
    "UnityEngine.UI.ScrollRect",
    "UnityEngine.UI.Selectable",
    "UnityEngine.UI.Button",
    "UnityEngine.UI.Image",
    "UnityEngine.UI.RawImage",
    "UnityEngine.UI.Shadow",
    "UnityEngine.UI.Outline",
    "UnityEngine.UI.PositionAsUV1",
    "UnityEngine.UI.RectMask2D",
    "UnityEngine.UI.Mask",
    "Rust.UI.RustLayout",
    "Rust.UI.RustLayoutOrder",
    "Rust.UI.RustButton",
    "Rust.UI.RustToggle",
    "Rust.UI.RustSlider",
    "Rust.UI.RustWrapper",
    "Rust.UI.RustStyler",
    "Rust.UI.RustText",
    "Rust.UI.RustIcon",
    "Coffee.UIEffects.UIGradient",
    "Facepunch.Flexbox.FlexGraphicTransform",
];

const FLEX: &[&str] = &["Facepunch.Flexbox.FlexElement", "Facepunch.Flexbox.FlexColumnsElement", "Facepunch.Flexbox.FlexAspectRatio", "Facepunch.Flexbox.FlexText", "Rust.UI.RustFlexText"];

pub const STYLE_ASSET: &str = "Rust.UI.StyleAsset";

/// By `Namespace.Class` (a native component: its class name). A subclass of a ported class is not ported.
pub fn port_of(script: &str) -> Port {
    match script {
        "UnityEngine.UI.CanvasScaler" => Port::Scaler,
        "CanvasRenderer" => Port::Implicit,
        s if UI.contains(&s) => Port::Ui,
        s if FLEX.contains(&s) => Port::Flex,
        "Facepunch.Flexbox.FlexTransition" => Port::Transition,
        _ => Port::Opaque,
    }
}

/// Native classes a UI hierarchy carries, by class id.
pub fn native_class(id: i32) -> String {
    let name = match id {
        1 => "GameObject",
        4 => "Transform",
        21 => "Material",
        28 => "Texture2D",
        48 => "Shader",
        74 => "AnimationClip",
        82 => "AudioSource",
        83 => "AudioClip",
        91 => "AnimatorController",
        95 => "Animator",
        111 => "Animation",
        114 => "MonoBehaviour",
        115 => "MonoScript",
        128 => "Font",
        198 => "ParticleSystem",
        199 => "ParticleSystemRenderer",
        212 => "SpriteRenderer",
        213 => "Sprite",
        222 => "CanvasRenderer",
        223 => "Canvas",
        224 => "RectTransform",
        225 => "CanvasGroup",
        328 => "VideoPlayer",
        687078895 => "SpriteAtlas",
        _ => return format!("class {id}"),
    };
    name.to_string()
}
