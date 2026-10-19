use super::*;
use std::collections::BTreeMap;

fn map(entries: Vec<(&str, Value<'static>)>) -> Value<'static> {
    Value::Map(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect::<BTreeMap<_, _>>(),
    )
}

fn s(v: &str) -> Value<'static> {
    Value::Str(v.to_string())
}

fn prop(name: &str, attributes: &[&str]) -> Property {
    Property {
        name: name.into(),
        description: String::new(),
        attributes: attributes.iter().map(|a| a.to_string()).collect(),
        kind: PropKind::Float,
        flags: 0,
        default: [0.0; 4],
        default_texture: String::new(),
    }
}

#[test]
fn toggle_and_enum_keywords() {
    assert_eq!(prop("_Foo", &["Toggle"]).keywords(), ["_FOO_ON"]);
    assert_eq!(prop("_Foo", &["Toggle(_BAR)"]).keywords(), ["_BAR"]);
    assert_eq!(prop("_Foo", &["ToggleOff"]).keywords(), ["_FOO_OFF"]);
    assert_eq!(
        prop("_Mode", &["KeywordEnum(None, Add Mul)"]).keywords(),
        ["_MODE_NONE", "_MODE_ADD_MUL"]
    );
    assert!(prop("_N", &["Normal"]).keywords().is_empty());
    assert!(prop("_N", &["Normal"]).has_attribute("Normal"));
    assert!(prop("_K", &["KeywordEnum(A)"]).has_attribute("KeywordEnum"));
}

#[test]
fn parses_props_passes_and_tags() -> Result<(), &'static str> {
    let driven = |val: f64, name: &str| map(vec![("val", Value::Float(val)), ("name", s(name))]);
    let state = map(vec![
        ("m_Name", s("FORWARD")),
        (
            "rtBlend0",
            map(vec![
                ("srcBlend", driven(5.0, "<noninit>")),
                ("destBlend", driven(10.0, "_DstBlend")),
            ]),
        ),
        ("zWrite", driven(1.0, "_ZWrite")),
        ("culling", driven(2.0, "")),
        (
            "m_Tags",
            map(vec![("tags", map(vec![("LIGHTMODE", s("FORWARDBASE"))]))]),
        ),
    ]);
    let form = map(vec![
        ("m_Name", s("Rust/Standard")),
        (
            "m_PropInfo",
            map(vec![(
                "m_Props",
                Value::Array(vec![map(vec![
                    ("m_Name", s("_Color")),
                    ("m_Description", s("Color")),
                    ("m_Attributes", Value::Array(vec![s("HDR")])),
                    ("m_Type", Value::Int(0)),
                    ("m_DefValue[0]", Value::Float(1.0)),
                    ("m_DefValue[3]", Value::Float(0.5)),
                ])]),
            )]),
        ),
        (
            "m_SubShaders",
            Value::Array(vec![map(vec![
                (
                    "m_Tags",
                    map(vec![("tags", map(vec![("Queue", s("AlphaTest"))]))]),
                ),
                ("m_LOD", Value::Int(300)),
                (
                    "m_Passes",
                    Value::Array(vec![map(vec![("m_State", state)])]),
                ),
            ])]),
        ),
        ("m_KeywordNames", Value::Array(vec![s("_ALPHATEST_ON")])),
    ]);
    let sh = parse(&map(vec![("m_Name", s("x")), ("m_ParsedForm", form)]));
    assert_eq!(sh.name, "Rust/Standard");
    assert_eq!(sh.keywords, ["_ALPHATEST_ON"]);
    let c = sh.prop("_Color").ok_or("no _Color")?;
    assert_eq!((c.kind, c.default), (PropKind::Color, [1.0, 0.0, 0.0, 0.5]));
    assert!(c.has_attribute("HDR"));
    assert_eq!(sh.queue(), 2450);
    let p = sh.main_pass().ok_or("no forward pass")?;
    assert_eq!(p.name, "FORWARD");
    assert_eq!(p.state.dst_blend.property.as_deref(), Some("_DstBlend"));
    assert_eq!(p.state.src_blend.property, None, "<noninit> is a constant");
    assert_eq!(p.state.cull.value, cull::BACK);
    assert_eq!(p.state.z_write.resolve(|_| Some(0.0)), 0.0);
    Ok(())
}
