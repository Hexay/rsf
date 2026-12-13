//! A TextMeshProUGUI as Rust.UI's controls use it: RustText's auto-size and RustIcon's glyph, over the colour,
//! margin and text setters. The measurement is the oracle stand-in's formula (tools/uioracle/shim), not TMP's:
//! TODO: take preferred values from rsf-tmp once the stand-in is retired.

use rsf_unity::mathf;

use crate::color_block::color_eq;
use crate::graphic::Color;
use crate::tree::{CompId, Kind, NodeId, Ui, Vec2};
use crate::writes::Write;

#[derive(Clone, Debug)]
pub struct Text {
    pub color: Color,
    pub margin: [f32; 4],
    /// `RustIcon._icon`; None on a RustText.
    pub icon: Option<i32>,
    pub auto_set_width: bool,
    pub auto_set_height: bool,
    pub auto_size_parent: bool,
    pub min_width: f32,
    pub max_width: f32,
    pub min_height: f32,
    pub max_height: f32,
    /// The stand-in's inputs: the text's one-line width, its line height, `TMP_FontAsset.normalSpacingOffset`.
    pub natural_width: f32,
    pub line_height: f32,
    pub normal_spacing_offset: f32,
}

/// TMP's `GetPreferredValues(text, width, ∞)` of a RustText, when a text engine stands behind the tree
/// (crates/rsf-tmp through rsf-uiload); without one the stand-in's formula answers.
pub trait TextMeasure {
    fn preferred_values(&self, c: CompId, width: f32) -> Vec2;

    /// TMP's `OnRectTransformDimensionsChange` on an active text.
    fn rect_changed(&self, _c: CompId, _size: Vec2, _pivot: Vec2) {}
}

impl Default for Text {
    fn default() -> Self {
        Self {
            color: [1.0; 4],
            margin: [0.0; 4],
            icon: None,
            auto_set_width: false,
            auto_set_height: false,
            auto_size_parent: false,
            min_width: 30.0,
            max_width: f32::INFINITY,
            min_height: 0.0,
            max_height: f32::INFINITY,
            natural_width: 0.0,
            line_height: 0.0,
            normal_spacing_offset: 0.0,
        }
    }
}

/// port: Vector4.op_Equality
pub(crate) fn vector4_eq(lhs: [f32; 4], rhs: [f32; 4]) -> bool {
    let [num, num2, num3, num4] = [0, 1, 2, 3].map(|i| lhs[i] - rhs[i]);
    num * num + num2 * num2 + num3 * num3 + num4 * num4 < 9.999_999_4e-11
}

impl Ui {
    pub fn text(&self, c: CompId) -> &Text {
        match &self.comp(c).kind {
            Kind::Text(t) => t,
            _ => panic!("not a text"),
        }
    }

    fn text_mut(&mut self, c: CompId) -> &mut Text {
        match &mut self.comp_mut(c).kind {
            Kind::Text(t) => t,
            _ => panic!("not a text"),
        }
    }

    /// TMP_Text.color's guard: a colour `==` the stored one is dropped.
    pub fn text_set_color(&mut self, c: CompId, value: Color) {
        self.write(|| Write::TextColor(c, value));
        if !color_eq(self.text(c).color, value) {
            self.text_mut(c).color = value;
        }
    }

    /// TMP_Text.margin's guard, like the colour's.
    pub fn text_set_margin(&mut self, c: CompId, value: [f32; 4]) {
        self.write(|| Write::TextMargin(c, value));
        if !vector4_eq(self.text(c).margin, value) {
            self.text_mut(c).margin = value;
        }
    }

    /// port: RustIcon.set_Icon
    /// port: RustIcon.SetIcon
    pub fn rust_icon_set_icon(&mut self, c: CompId, value: i32) {
        self.text_mut(c).icon = Some(value);
        // gotcha: char.ConvertFromUtf32 throws on a surrogate or a value past U+10FFFF; nothing is written then.
        if let Some(glyph) = u32::try_from(value).ok().and_then(char::from_u32) {
            self.write(|| Write::TextValue(c, glyph.to_string()));
        }
    }

    /// The stand-in's `GetPreferredValues(text, width, ∞)`.
    fn text_preferred_values(&self, c: CompId, width: f32) -> Vec2 {
        if let Some(measure) = &self.text_measure {
            return measure.preferred_values(c, width);
        }
        let text = self.text(c);
        let w = if text.natural_width < width { text.natural_width } else { width };
        let lines = if w > 0.0 { mathf::ceil(text.natural_width / w) } else { 1.0 };
        [w, lines * text.line_height]
    }

    /// port: RectTransformEx.DoAutoLayout
    pub(crate) fn do_auto_layout(&mut self, trans: NodeId) {
        let mut trans = Some(trans);
        while let Some(node) = trans {
            if let Some(&component) = self.components_where(node, |k| matches!(k, Kind::RustLayout(_))).first() {
                self.logged_exceptions += u32::from(self.rust_layout_do_layout(component).is_err());
            }
            trans = self.nodes[node].parent;
        }
    }

    /// port: RustText.DoAutoSize — the stand-in's font is never null.
    pub fn rust_text_do_auto_size(&mut self, c: CompId) {
        let text = self.text(c).clone();
        if text.auto_set_width {
            let mut preferred_values = self.text_preferred_values(c, f32::INFINITY);
            preferred_values[0] = mathf::clamp(preferred_values[0], text.min_width, text.max_width);
            self.set_width(c.node, preferred_values[0] + text.normal_spacing_offset);
            self.do_auto_layout(c.node);
            if text.auto_size_parent {
                // The original throws without a parent.
                let Some(trans2) = self.nodes[c.node].parent else { return };
                self.set_width(trans2, preferred_values[0]);
                self.do_auto_layout(trans2);
            }
        }
        if text.auto_set_height {
            let rect = self.rect(c.node);
            let margin = self.text(c).margin;
            let mut preferred_values2 = self.text_preferred_values(c, rect.width - (margin[0] + margin[2]));
            preferred_values2[1] = mathf::clamp(preferred_values2[1], text.min_height, text.max_height);
            self.set_height(c.node, preferred_values2[1]);
            self.do_auto_layout(c.node);
            if text.auto_size_parent {
                let Some(trans3) = self.nodes[c.node].parent else { return };
                self.set_height(trans3, preferred_values2[1]);
                self.do_auto_layout(trans3);
            }
        }
    }
}
