//! TextMeshPro's text layout (`TextMeshProUGUI` on a static atlas), judged bit-exact against the
//! install's Unity.TextMeshPro.dll by `tools/uioracle/tmp` — see docs/client/UI-PORT.md § TextMeshPro.
//!
//! Arithmetic keeps the original's operand order and its `0f - x` spellings: both show in the bits.
//!
//! Use (tests/common/scenario.rs is the worked example): `Fonts::new(sources)` from the serialized
//! tables (`FontSource`; index 0 or `font_asset` is the component's font), `TextState::new(fonts,
//! settings)`, set the serialized properties (`text` as UTF-16, `rect_size`, `rect_pivot`,
//! `font_size`, ...), `init()` once (Awake / OnEnable), then
//! - `rebuild()` = one layout: `text_info` (characters, lines, words, links, pages, one mesh per
//!   material reference), `font_size` after auto-size, `is_text_truncated`;
//! - `get_preferred_values()` / `get_preferred_values_in(width, height)` / `get_rendered_values()`:
//!   the sizes a layout group asks for. The first two re-parse the text themselves; the vectors
//!   only judge them called after a `rebuild()`. `get_rendered_values` measures the last layout.
//!
//! A state is one component; the C# statics it shares with other components are per state here.

pub mod chars;
pub mod font;
pub mod font_lookup;
pub mod font_read;
pub mod hash;
pub mod info;
pub mod layout;
mod layout_adjust;
mod layout_advance;
mod layout_decor;
mod layout_element;
mod layout_finish;
mod layout_line;
mod layout_newline;
mod layout_overflow;
mod layout_quad;
mod layout_util;
mod layout_uv;
mod layout_visible;
mod layout_words;
pub mod margin;
pub mod material;
pub mod mesh;
pub mod padding;
pub mod parse;
pub mod preferred;
mod preferred_adjust;
mod preferred_break;
mod preferred_calc;
mod preferred_element;
mod preferred_util;
mod preferred_wrap;
pub mod settings;
pub mod sizes;
pub mod stack;
pub mod state;
mod state_flow;
mod state_new;
pub mod tags;
mod tags_layout;
mod tags_misc;
mod tags_style;
pub mod tags_util;
pub mod types;

pub use state::TextState;

impl TextState {
    /// port: TextMeshProUGUI.OnPreRenderCanvas
    ///
    /// `init` must have run (Awake / OnEnable).
    pub fn rebuild(&mut self) {
        self.parse_input_text();
        if self.enable_auto_sizing {
            self.font_size = types::clamp(self.font_size_base, self.font_size_min, self.font_size_max);
        }
        self.max_font_size = self.font_size_max;
        self.min_font_size = self.font_size_min;
        self.line_spacing_delta = 0.0;
        self.char_width_adj_delta = 0.0;
        self.is_text_truncated = false;
        self.is_auto_size_point_size_set = false;
        self.auto_size_iteration_count = 0;
        while !self.is_auto_size_point_size_set {
            self.generate_text_mesh();
            self.auto_size_iteration_count += 1;
        }
    }
}
