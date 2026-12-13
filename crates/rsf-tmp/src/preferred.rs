//! Preferred and rendered sizes. `CalculatePreferredValues` itself: preferred_calc.rs.

use crate::state::TextState;
use crate::types::*;

/// `UnityEngine.Bounds`: stored as center + extents, so `size` is a round trip through `* 0.5`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub center: V3,
    pub extents: V3,
}

impl Bounds {
    /// port: Bounds..ctor(Vector3, Vector3)
    pub fn new(center: V3, size: V3) -> Self {
        Self { center, extents: v3(size.x * 0.5, size.y * 0.5, size.z * 0.5) }
    }

    /// port: Bounds.size
    pub fn size(&self) -> V3 {
        v3(self.extents.x * 2.0, self.extents.y * 2.0, self.extents.z * 2.0)
    }
}

fn bounds_of(extents: Extents) -> Bounds {
    let size = v2(extents.max.x - extents.min.x, extents.max.y - extents.min.y);
    let center = v2((extents.min.x + extents.max.x) / 2.0, (extents.min.y + extents.max.y) / 2.0);
    Bounds::new(v3(center.x, center.y, 0.0), v3(size.x, size.y, 0.0))
}

impl TextState {
    /// port: TMP_Text.GetPreferredValues()
    ///
    /// The dirty flags are set right before each read, so neither cached value is ever returned.
    pub fn get_preferred_values(&mut self) -> V2 {
        let x = self.get_preferred_width();
        let y = self.get_preferred_height();
        v2(x, y)
    }

    /// port: TMP_Text.GetPreferredValues(float, float)
    pub fn get_preferred_values_in(&mut self, width: f32, height: f32) -> V2 {
        self.is_calculating_preferred_values = true;
        self.parse_input_text();
        let margin = v2(width, height);
        let x = self.get_preferred_width_in(margin);
        let y = self.get_preferred_height_in(margin);
        v2(x, y)
    }

    /// port: TMP_Text.GetPreferredValues(string, float, float) — of the component's own text, which
    /// `SetTextInternal` lays into the arrays as `ParseInputText` does. Unlike the overload above, the width
    /// is measured in the text's own wrapping mode (`GetPreferredWidth(Vector2, TextWrappingModes)`).
    pub fn get_preferred_values_of_text(&mut self, width: f32, height: f32) -> V2 {
        self.is_calculating_preferred_values = true;
        self.parse_input_text();
        let margin = v2(width, height);
        let mut font_size = self.begin_preferred_query();
        self.auto_size_iteration_count = 0;
        let wrap_mode = self.text_wrapping_mode;
        let x = self.calculate_preferred_values(&mut font_size, margin, false, wrap_mode).x;
        let y = self.get_preferred_height_in(margin);
        v2(x, y)
    }

    fn preferred_width_wrap_mode(&self) -> i32 {
        if self.text_wrapping_mode != wrap::NORMAL && self.text_wrapping_mode != wrap::NO_WRAP {
            wrap::PRESERVE_WHITESPACE_NO_WRAP
        } else {
            wrap::NO_WRAP
        }
    }

    fn begin_preferred_query(&mut self) -> f32 {
        let font_size = if self.enable_auto_sizing { self.font_size_max } else { self.font_size };
        self.min_font_size = self.font_size_min;
        self.max_font_size = self.font_size_max;
        self.char_width_adj_delta = 0.0;
        font_size
    }

    /// port: TMP_Text.GetPreferredWidth()
    pub fn get_preferred_width(&mut self) -> f32 {
        let mut font_size = self.begin_preferred_query();
        self.is_calculating_preferred_values = true;
        self.parse_input_text();
        self.auto_size_iteration_count = 0;
        let wrap_mode = self.preferred_width_wrap_mode();
        self.calculate_preferred_values(&mut font_size, LARGE_POSITIVE_V2, false, wrap_mode).x
    }

    /// port: TMP_Text.GetPreferredWidth(Vector2)
    fn get_preferred_width_in(&mut self, margin: V2) -> f32 {
        let mut font_size = self.begin_preferred_query();
        self.auto_size_iteration_count = 0;
        let wrap_mode = self.preferred_width_wrap_mode();
        self.calculate_preferred_values(&mut font_size, margin, false, wrap_mode).x
    }

    /// port: TMP_Text.GetPreferredHeight()
    pub fn get_preferred_height(&mut self) -> f32 {
        let font_size = self.begin_preferred_query();
        let margin = v2(if self.margin_width != 0.0 { self.margin_width } else { LARGE_POSITIVE_FLOAT }, LARGE_POSITIVE_FLOAT);
        self.is_calculating_preferred_values = true;
        self.parse_input_text();
        self.preferred_height_loop(font_size, margin)
    }

    /// port: TMP_Text.GetPreferredHeight(Vector2)
    fn get_preferred_height_in(&mut self, margin: V2) -> f32 {
        let font_size = self.begin_preferred_query();
        self.preferred_height_loop(font_size, margin)
    }

    fn preferred_height_loop(&mut self, mut font_size: f32, margin: V2) -> f32 {
        self.is_auto_size_point_size_set = false;
        self.auto_size_iteration_count = 0;
        let mut result = 0.0;
        while !self.is_auto_size_point_size_set {
            let auto_sizing = self.enable_auto_sizing;
            let wrap_mode = self.text_wrapping_mode;
            result = self.calculate_preferred_values(&mut font_size, margin, auto_sizing, wrap_mode).y;
            self.auto_size_iteration_count += 1;
        }
        result
    }

    /// port: TMP_Text.GetRenderedValues()
    pub fn get_rendered_values(&mut self) -> V2 {
        let size = self.get_text_bounds().size();
        v2(size.x, size.y)
    }

    /// port: TMP_Text.GetRenderedValues(bool)
    pub fn get_rendered_values_of(&self, only_visible_characters: bool) -> V2 {
        let size = self.get_text_bounds_of(only_visible_characters).size();
        v2(size.x, size.y)
    }

    /// port: TMP_Text.GetRenderedWidth()
    pub fn get_rendered_width(&mut self) -> f32 {
        self.get_rendered_values().x
    }

    /// port: TMP_Text.GetRenderedHeight()
    pub fn get_rendered_height(&mut self) -> f32 {
        self.get_rendered_values().y
    }

    /// port: TMP_Text.GetCompoundBounds
    pub fn get_compound_bounds(&self) -> Bounds {
        Bounds::default()
    }

    /// port: TMP_Text.GetTextBounds()
    pub fn get_text_bounds(&self) -> Bounds {
        let info = &self.text_info;
        if info.character_count > info.character_info.len() as i32 {
            return Bounds::default();
        }
        let mut extents = Extents { min: LARGE_POSITIVE_V2, max: LARGE_NEGATIVE_V2 };
        for c in info.character_info.iter().take(info.character_count.max(0) as usize) {
            if c.is_visible {
                extents.min.x = min(extents.min.x, c.origin);
                extents.min.y = min(extents.min.y, c.descender);
                extents.max.x = max(extents.max.x, c.x_advance);
                extents.max.y = max(extents.max.y, c.ascender);
            }
        }
        bounds_of(extents)
    }

    /// port: TMP_Text.GetTextBounds(bool)
    pub fn get_text_bounds_of(&self, only_visible_characters: bool) -> Bounds {
        let info = &self.text_info;
        let mut extents = Extents { min: LARGE_POSITIVE_V2, max: LARGE_NEGATIVE_V2 };
        let mut i = 0;
        while i < info.character_count {
            let c = &info.character_info[i as usize];
            if (i > self.max_visible_characters || c.line_number > self.max_visible_lines) && only_visible_characters {
                break;
            }
            if !only_visible_characters || c.is_visible {
                extents.min.x = min(extents.min.x, c.origin);
                extents.min.y = min(extents.min.y, c.descender);
                extents.max.x = max(extents.max.x, c.x_advance);
                extents.max.y = max(extents.max.y, c.ascender);
            }
            i += 1;
        }
        bounds_of(extents)
    }
}
