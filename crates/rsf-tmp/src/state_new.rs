//! A freshly constructed component: the C# field initializers.

use crate::font::Fonts;
use crate::info::TextInfo;
use crate::settings::Settings;
use crate::stack::Stack;
use crate::state::*;
use crate::types::*;

impl TextState {
    pub fn new(fonts: Fonts, settings: Settings) -> Self {
        Self {
            flow: Flow::default(),
            fonts,
            settings,
            text: Vec::new(),
            font_asset: 0,
            is_right_to_left: false,
            font_color32: Color32::WHITE,
            font_color: [1.0; 4],
            override_html_colors: false,
            font_size: -99.0,
            font_size_base: 36.0,
            font_weight: weight::REGULAR,
            enable_auto_sizing: false,
            font_size_min: 0.0,
            font_size_max: 0.0,
            font_style: style::NORMAL,
            horizontal_alignment: align::LEFT,
            vertical_alignment: align::TOP,
            character_spacing: 0.0,
            character_horizontal_scale: 1.0,
            word_spacing: 0.0,
            line_spacing: 0.0,
            line_spacing_max: 0.0,
            paragraph_spacing: 0.0,
            char_width_max_adj: 0.0,
            text_wrapping_mode: wrap::NO_WRAP,
            word_wrapping_ratios: 0.4,
            overflow_mode: overflow::OVERFLOW,
            enable_kerning: false,
            active_font_features: vec![0],
            enable_extra_padding: false,
            is_rich_text: true,
            parse_ctrl_characters: true,
            horizontal_mapping: mapping::CHARACTER,
            vertical_mapping: mapping::CHARACTER,
            uv_line_offset: 0.0,
            geometry_sorting_order: 0,
            first_visible_character: 0,
            max_visible_characters: 99999,
            max_visible_words: 99999,
            max_visible_lines: 99999,
            use_max_visible_descender: true,
            page_to_display: 1,
            margin: V4::default(),
            rect_size: V2::default(),
            rect_pivot: v2(0.5, 0.5),
            is_sdf_shader: false,
            font_weight_internal: weight::REGULAR,
            max_font_size: 0.0,
            min_font_size: 0.0,
            auto_size_iteration_count: 0,
            auto_size_max_iteration_count: 100,
            is_auto_size_point_size_set: false,
            is_using_bold: false,
            duo_space: false,
            line_spacing_delta: 0.0,
            line_height: LARGE_NEGATIVE_FLOAT,
            char_width_adj_delta: 0.0,
            is_character_wrapping_enabled: false,
            is_ignoring_alignment: false,
            first_overflow_character_index: -1,
            is_text_truncated: false,
            is_masking_enabled: false,
            is_new_page: false,
            margin_width: 0.0,
            margin_height: 0.0,
            width: -1.0,
            text_info: TextInfo::default(),
            is_calculating_preferred_values: false,
            tag_line_indent: 0.0,
            tag_indent: 0.0,
            is_text_layout_phase: false,
            text_backing_array: vec![0; 4],
            text_processing_array: vec![TextElement::default(); 8],
            internal_text_processing_array_size: 0,
            internal_character_info: Vec::new(),
            total_character_count: 0,
            character_count: 0,
            last_character_of_line: 0,
            page_number: 0,
            element_ascender: 0.0,
            start_of_line_descender: 0.0,
            tab_spacing: 0.0,
            spacing: 0.0,
            padding: 0.0,
            text_element_type: 0,
            cached_text_element: None,
            ellipsis: SpecialCharacter::default(),
            underline: SpecialCharacter::default(),
            rect_transform_corners: [V3::default(); 4],
            material_references: vec![MaterialReference::default(); 4],
            material_reference_index_lookup: Vec::new(),
            fallback_materials: Vec::new(),
            text_alignment: 65535,
            html_tag: vec![0; 128],
            xml_attribute: [TagAttribute::default(); 8],
            attribute_parameter_values: [0.0; 16],
            saved_word_wrap_state: WordWrapState::default(),
            saved_line_state: WordWrapState::default(),
            saved_ellipsis_state: WordWrapState::default(),
            saved_last_valid_state: WordWrapState::default(),
            saved_soft_line_break_state: WordWrapState::default(),
            ellipsis_insertion_candidate_stack: Stack::with_rollover(8, 8),
        }
    }

    /// port: TMP_Text.SaveWordWrappingState
    ///
    /// `previous` is the state being overwritten: its line info survives when the line array is too short.
    pub fn save_word_wrapping_state(&self, previous: &WordWrapState, index: i32, count: i32) -> WordWrapState {
        let line_info = self.text_info.line_info.get(self.flow.line_number as usize).copied().unwrap_or(previous.line_info);
        WordWrapState { previous_word_break: index, total_character_count: count, visible_link_count: self.text_info.link_count, line_info, flow: self.flow.clone() }
    }

    /// port: TMP_Text.RestoreWordWrappingState
    pub fn restore_word_wrapping_state(&mut self, state: &WordWrapState) -> i32 {
        self.flow = state.flow.clone();
        self.character_count = state.total_character_count + 1;
        self.text_info.link_count = state.visible_link_count;
        if let Some(line) = self.text_info.line_info.get_mut(self.flow.line_number as usize) {
            *line = state.line_info;
        }
        state.previous_word_break
    }
}
