//! crates/rsf-tmp behind both ports' text measures: one `TextState` per text node answers
//! `GetPreferredValues` for a RustText (rsf-ugui) and for a FlexText / RustFlexText (rsf-flexbox).
//! Judged against the install's Rust.UI over its real TextMeshPro: tests/rusttext.rs.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use rsf_flexbox as flex;
use rsf_tmp::TextState;
use rsf_tmp::types::v2;

/// Shared by the two trees of one prefab; keys are node ids.
#[derive(Clone, Default)]
pub struct TmpMeasure(Rc<RefCell<HashMap<usize, TextState>>>);

impl TmpMeasure {
    /// `states`: each after `TextState::init` with its node's rect and pivot.
    pub fn new(states: HashMap<usize, TextState>) -> Self {
        Self(Rc::new(RefCell::new(states)))
    }

    /// port: TextMeshProUGUI.OnRectTransformDimensionsChange — the canvas scale factor never changes here;
    /// `m_PreviousRectTransformSize` and the pivot beside it are what `ComputeMarginSize` last read.
    /// True when the text took the change.
    pub fn rect_changed(&self, node: usize, size: [f32; 2], pivot: [f32; 2]) -> bool {
        let mut states = self.0.borrow_mut();
        let Some(state) = states.get_mut(&node) else { return false };
        let same = |a: f32, b: f32| (a - b).abs() < 0.0001;
        if same(size[0], state.rect_size.x) && same(size[1], state.rect_size.y) && same(pivot[0], state.rect_pivot.x) && same(pivot[1], state.rect_pivot.y) {
            return false;
        }
        (state.rect_size, state.rect_pivot) = (v2(size[0], size[1]), v2(pivot[0], pivot[1]));
        state.compute_margin_size();
        true
    }

    /// `m_currentFontAsset.normalSpacingOffset`
    pub fn normal_spacing_offset(&self, node: usize) -> Option<f32> {
        let states = self.0.borrow();
        let state = states.get(&node)?;
        Some(state.fonts.assets[state.flow.current_font_asset].source.normal_spacing_offset)
    }

    /// A node without a text measures as an empty one. `of_text`: the overload that names the text (RustText's).
    fn preferred_values(&self, node: usize, width: f32, height: f32, of_text: bool) -> [f32; 2] {
        self.0.borrow_mut().get_mut(&node).map_or([0.0; 2], |state| {
            let v = if of_text { state.get_preferred_values_of_text(width, height) } else { state.get_preferred_values_in(width, height) };
            [v.x, v.y]
        })
    }
}

impl flex::TextMeasure for TmpMeasure {
    fn preferred_values(&self, node: flex::NodeId, width: f32, height: f32) -> flex::Vec2 {
        let [x, y] = TmpMeasure::preferred_values(self, node, width, height, false);
        flex::Vec2::new(x, y)
    }

    fn normal_spacing_offset(&self, node: flex::NodeId) -> Option<f32> {
        TmpMeasure::normal_spacing_offset(self, node)
    }

    fn rect_changed(&self, node: flex::NodeId, size: flex::Vec2, pivot: flex::Vec2) -> bool {
        TmpMeasure::rect_changed(self, node, [size.x, size.y], [pivot.x, pivot.y])
    }
}

impl rsf_ugui::TextMeasure for TmpMeasure {
    fn preferred_values(&self, c: rsf_ugui::CompId, width: f32) -> rsf_ugui::Vec2 {
        TmpMeasure::preferred_values(self, c.node, width, f32::INFINITY, true)
    }

    fn rect_changed(&self, c: rsf_ugui::CompId, size: rsf_ugui::Vec2, pivot: rsf_ugui::Vec2) {
        TmpMeasure::rect_changed(self, c.node, size, pivot);
    }
}
