//! Component start-up state, margins and material padding.

use crate::info::TextInfo;
use crate::padding::{get_padding, is_masking_enabled};
use crate::state::TextState;
use crate::types::{feature, v2, v3, V2};

const ALIGNMENT_CONVERTED: i32 = 65535;

/// port: Vector2.op_Equality
#[allow(clippy::excessive_precision)]
fn approximately(a: V2, b: V2) -> bool {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy < 9.999_999_44e-11
}

/// port: TMP_Compatibility.ConvertTextAlignmentEnumValues
fn convert_text_alignment_enum_values(old: i32) -> i32 {
    const VERTICAL: [i32; 6] = [0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000];
    const HORIZONTAL: [i32; 4] = [1, 2, 4, 8];
    if (0..24).contains(&old) {
        VERTICAL[(old / 4) as usize] | HORIZONTAL[(old % 4) as usize]
    } else {
        0x101
    }
}

impl TextState {
    /// What `Awake` + `OnEnable` leave in the state once the serialized properties are set.
    ///
    /// port: TextMeshProUGUI.Awake, TextMeshProUGUI.OnEnable
    pub fn init(&mut self) {
        self.text_info = TextInfo::default();
        self.load_default_settings();
        self.load_font_asset();
        self.compute_margin_size();
    }

    /// port: TMP_Text.LoadDefaultSettings
    ///
    /// `TMP_Settings.autoSizeTextContainer` is not modelled.
    fn load_default_settings(&mut self) {
        if self.font_size == -99.0 {
            if approximately(self.rect_size, v2(100.0, 100.0)) {
                self.rect_size = self.settings.default_text_mesh_pro_ui_text_container_size;
            }
            self.text_wrapping_mode = self.settings.text_wrapping_mode;
            self.active_font_features = self.settings.font_features.clone();
            self.enable_extra_padding = self.settings.enable_extra_padding;
            self.parse_ctrl_characters = self.settings.enable_parse_escape_characters;
            self.font_size = self.settings.default_font_size;
            self.font_size_base = self.font_size;
            self.font_size_min = self.font_size * self.settings.default_auto_size_min_ratio;
            self.font_size_max = self.font_size * self.settings.default_auto_size_max_ratio;
        } else {
            if self.text_alignment < 255 {
                self.text_alignment = convert_text_alignment_enum_values(self.text_alignment);
            }
            if self.active_font_features == [0] {
                self.active_font_features.clear();
                if self.enable_kerning {
                    self.active_font_features.push(feature::KERN);
                }
            }
        }
        if self.text_alignment != ALIGNMENT_CONVERTED {
            self.horizontal_alignment = self.text_alignment & 255;
            self.vertical_alignment = self.text_alignment & 65280;
            self.text_alignment = ALIGNMENT_CONVERTED;
        }
    }

    /// port: TextMeshProUGUI.LoadFontAsset
    ///
    /// The shared material is always the font asset's own material (key `font_asset`).
    fn load_font_asset(&mut self) {
        self.get_special_characters(self.font_asset);
        self.padding = self.get_padding_for_material();
    }

    /// port: TextMeshProUGUI.ComputeMarginSize
    pub fn compute_margin_size(&mut self) {
        let width = self.rect_size.x;
        let height = self.rect_size.y;
        let x = (0.0 - self.rect_pivot.x) * width;
        let y = (0.0 - self.rect_pivot.y) * height;
        self.margin_width = width - self.margin.x - self.margin.z;
        self.margin_height = height - self.margin.y - self.margin.w;
        let x_max = width + x;
        let y_max = height + y;
        self.rect_transform_corners = [v3(x, y, 0.0), v3(x, y_max, 0.0), v3(x_max, y_max, 0.0), v3(x_max, y, 0.0)];
    }

    /// port: TMP_Text.GetPaddingForMaterial
    pub fn get_padding_for_material(&mut self) -> f32 {
        let (extra, bold) = (self.enable_extra_padding, self.is_using_bold);
        let material = &mut self.fonts.assets[self.font_asset].source.material;
        self.padding = get_padding(material, extra, bold);
        self.is_masking_enabled = is_masking_enabled(material);
        self.is_sdf_shader = material.has_property("_WeightNormal");
        self.padding
    }
}

#[cfg(test)]
mod tests {
    use super::convert_text_alignment_enum_values;

    #[test]
    fn legacy_alignment_values_map_to_flag_pairs() {
        assert_eq!(convert_text_alignment_enum_values(0), 257);
        assert_eq!(convert_text_alignment_enum_values(5), 514);
        assert_eq!(convert_text_alignment_enum_values(11), 1032);
        assert_eq!(convert_text_alignment_enum_values(14), 2052);
        assert_eq!(convert_text_alignment_enum_values(17), 4098);
        assert_eq!(convert_text_alignment_enum_values(23), 8200);
        assert_eq!(convert_text_alignment_enum_values(24), 257);
    }
}
