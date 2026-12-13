//! Facepunch.Flexbox's components from their serialized fields.

use rsf_flexbox::*;
use serde_json::{Map, Value as Json};

use crate::fields::{Fields, set};

const ALIGN: [FlexAlign; 4] = [FlexAlign::Start, FlexAlign::End, FlexAlign::Center, FlexAlign::Stretch];

fn length(f: &mut Fields<'_>) -> FlexLength {
    let mut length = FlexLength::default();
    set(&mut length.has_value, f.flag("HasValue"));
    set(&mut length.value, f.float("Value"));
    set(&mut length.unit, f.pick("Unit", &[FlexUnit::Pixels, FlexUnit::Percent]));
    length
}

fn value(f: &mut Fields<'_>) -> FlexValue {
    let mut value = FlexValue::default();
    set(&mut value.has_value, f.flag("HasValue"));
    set(&mut value.value, f.float("Value"));
    value
}

fn padding(f: &mut Fields<'_>) -> FlexPadding {
    let mut p = FlexPadding::default();
    set(&mut p.left, f.float("left"));
    set(&mut p.right, f.float("right"));
    set(&mut p.top, f.float("top"));
    set(&mut p.bottom, f.float("bottom"));
    p
}

/// `limits`: the names of the four size limits (RustFlexText's carry a prefix: RustText has floats under the plain names).
fn item(f: &mut Fields<'_>, grow: i32, limits: [&str; 4]) -> ItemStyle {
    let mut item = ItemStyle::new(grow);
    set(&mut item.basis, f.nested("Basis", length));
    set(&mut item.grow, f.int("Grow"));
    set(&mut item.shrink, f.int("Shrink"));
    set(&mut item.align_self, f.nested("AlignSelf", |f| {
        let mut align = FlexAlignSelf::default();
        set(&mut align.has_value, f.flag("HasValue"));
        set(&mut align.value, f.pick("Value", &ALIGN));
        align
    }));
    set(&mut item.min_width, f.nested(limits[0], length));
    set(&mut item.max_width, f.nested(limits[1], length));
    set(&mut item.min_height, f.nested(limits[2], length));
    set(&mut item.max_height, f.nested(limits[3], length));
    item
}

fn base(f: &mut Fields<'_>) -> ElementBase {
    let mut base = ElementBase::default();
    set(&mut base.override_preferred_width, f.nested("OverridePreferredWidth", value));
    set(&mut base.override_preferred_height, f.nested("OverridePreferredHeight", value));
    set(&mut base.is_absolute, f.flag("IsAbsolute"));
    set(&mut base.auto_size_x, f.flag("AutoSizeX"));
    set(&mut base.auto_size_y, f.flag("AutoSizeY"));
    base
}

/// A FlexTransition from its fields, which are left as the port read them; a definition's `Object` is a node or -1.
pub fn transition(fields: &mut Map<String, Json>) -> FlexTransition {
    let mut transition = FlexTransition::default();
    for def in fields.get_mut("Transitions").and_then(Json::as_array_mut).into_iter().flatten().filter_map(Json::as_object_mut) {
        let mut f = Fields::new(def, &[]);
        let mut d = Definition::default();
        set(&mut d.property, f.int("Property"));
        set(&mut d.object, f.rect("Object"));
        set(&mut d.from_float, f.float("FromFloat"));
        set(&mut d.to_float, f.float("ToFloat"));
        set(&mut d.from_color, f.color("FromColor"));
        set(&mut d.to_color, f.color("ToColor"));
        set(&mut d.duration, f.float("Duration"));
        set(&mut d.ease, f.int("Ease"));
        d.curve = f.curve("Curve").map(Into::into);
        f.finish();
        transition.transitions.push(d);
    }
    let mut f = Fields::new(fields, &[]);
    set(&mut transition.play_on_awake, f.flag("_playOnAwake"));
    f.keep("Transitions");
    f.finish();
    transition
}

/// A `Port::Flex` component built from its fields, which are left as the port read them.
pub fn build(class: &str, fields: &mut Map<String, Json>, enabled: bool) -> Option<FlexNode> {
    let mut f = Fields::new(fields, &[]);
    let (grow, kind) = match class {
        "FlexElement" => {
            use FlexJustify::*;
            let mut el = FlexElement::default();
            set(&mut el.flex_direction, f.pick("FlexDirection", &[FlexDirection::Row, FlexDirection::RowReverse, FlexDirection::Column, FlexDirection::ColumnReverse]));
            set(&mut el.justify_content, f.pick("JustifyContent", &[Start, End, Center, SpaceBetween, SpaceAround, SpaceEvenly]));
            set(&mut el.align_items, f.pick("AlignItems", &ALIGN));
            set(&mut el.padding, f.nested("Padding", padding));
            set(&mut el.gap, f.float("Gap"));
            (0, Kind::Element(base(&mut f), el))
        }
        "FlexColumnsElement" => {
            let mut col = FlexColumnsElement::default();
            set(&mut col.padding, f.nested("Padding", padding));
            set(&mut col.horizontal_spacing, f.float("HorizontalSpacing"));
            set(&mut col.vertical_spacing, f.float("VerticalSpacing"));
            set(&mut col.fixed_column_count, f.flag("FixedColumnCount"));
            set(&mut col.column_count, f.int("ColumnCount"));
            set(&mut col.column_min_width, f.int("ColumnMinWidth"));
            set(&mut col.vertical_fill, f.flag("VerticalFill"));
            (0, Kind::Columns(base(&mut f), col))
        }
        "FlexAspectRatio" => {
            let mut aspect = FlexAspectRatio::default();
            set(&mut aspect.aspect_ratio, f.xy("AspectRatio").map(|v| Vec2::new(v[0], v[1])));
            (1, Kind::AspectRatio(aspect))
        }
        "FlexText" => (1, Kind::Text(FlexText::default())),
        "RustFlexText" => (1, Kind::Text(FlexText { rust: true, ..FlexText::default() })),
        _ => return None,
    };
    let limits = if class == "RustFlexText" { ["FlexMinWidth", "FlexMaxWidth", "FlexMinHeight", "FlexMaxHeight"] } else { ["MinWidth", "MaxWidth", "MinHeight", "MaxHeight"] };
    let item = item(&mut f, grow, limits);
    f.finish();
    Some(FlexNode { item, kind, enabled })
}
