//! `Flow` / `WordWrapState` initial values.

use crate::info::LineInfo;
use crate::stack::{FontStyleStack, Stack};
use crate::state::{Flow, WordWrapState};
use crate::types::*;

impl Default for Flow {
    fn default() -> Self {
        Self {
            current_font_asset: 0,
            current_material_index: 0,
            line_visible_character_count: 0,
            line_visible_space_count: 0,
            first_character_of_line: 0,
            first_visible_character_of_line: 0,
            last_visible_character_of_line: 0,
            font_style_internal: 0,
            italic_angle: 0,
            font_scale_multiplier: 0.0,
            current_font_size: 0.0,
            x_advance: 0.0,
            max_cap_height: 0.0,
            max_text_ascender: 0.0,
            element_descender: 0.0,
            start_of_line_ascender: 0.0,
            max_line_ascender: 0.0,
            max_line_descender: 0.0,
            page_ascender: 0.0,
            preferred_width: 0.0,
            preferred_height: 0.0,
            rendered_width: 0.0,
            rendered_height: 0.0,
            mesh_extents: Extents::default(),
            line_number: 0,
            line_offset: 0.0,
            baseline_offset: 0.0,
            is_driven_line_spacing: false,
            last_base_glyph_index: 0,
            c_spacing: 0.0,
            mono_spacing: 0.0,
            line_justification: 0,
            margin_left: 0.0,
            margin_right: 0.0,
            // `new Color(255, 255, 255, 128)` through the Color -> Color32 conversion clamps to white.
            html_color: Color32::WHITE,
            underline_color: Color32::WHITE,
            strikethrough_color: Color32::WHITE,
            highlight_state: HighlightState { color: Color32::WHITE, padding: Offset::default() },
            is_non_breaking_space: false,
            tag_no_parsing: false,
            fx_rotation: [0.0; 4],
            fx_scale: V3::default(),
            font_style_stack: FontStyleStack::default(),
            italic_angle_stack: Stack::new(16),
            color_stack: Stack::new(16),
            underline_color_stack: Stack::new(16),
            strikethrough_color_stack: Stack::new(16),
            highlight_state_stack: Stack::new(16),
            size_stack: Stack::new(16),
            indent_stack: Stack::new(16),
            font_weight_stack: Stack::new(8),
            baseline_offset_stack: Stack::new(16),
            action_stack: Stack::new(16),
            material_reference_stack: Stack::new(16),
            line_justification_stack: Stack::new(16),
        }
    }
}

impl Default for WordWrapState {
    /// `default(WordWrapState)` has null stack arrays; nothing reads a state before a save fills it.
    fn default() -> Self {
        Self { previous_word_break: 0, total_character_count: 0, visible_link_count: 0, line_info: LineInfo::default(), flow: Flow::default() }
    }
}
