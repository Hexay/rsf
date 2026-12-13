//! LayoutRebuilder and the layout half of CanvasUpdateRegistry. A LayoutRebuilder is its layout root:
//! two are equal when their transforms are, and the pool they come from has no effect.

use rsf_unity::dotnet_sort;

use crate::group::GroupKind;
use crate::tree::{CanvasElement, CompId, Kind, NodeId, Ui};

/// What a layout pass can throw; `CanvasUpdateRegistry.PerformUpdate` logs it and goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutException {
    DivideByZero,
    NullReference,
}

#[derive(Clone, Copy)]
enum Action {
    CalculateLayoutInputHorizontal,
    SetLayoutHorizontal,
    CalculateLayoutInputVertical,
    SetLayoutVertical,
}

impl Ui {
    /// port: LayoutRebuilder.ForceRebuildLayoutImmediate
    pub fn force_rebuild_layout_immediate(&mut self, layout_root: NodeId) -> Result<(), LayoutException> {
        self.rebuild(layout_root)
    }

    /// port: LayoutRebuilder.Rebuild — the `CanvasUpdate.Layout` stage; the other stages do nothing.
    fn rebuild(&mut self, to_rebuild: NodeId) -> Result<(), LayoutException> {
        self.perform_layout_calculation(to_rebuild, Action::CalculateLayoutInputHorizontal)?;
        self.perform_layout_control(to_rebuild, Action::SetLayoutHorizontal)?;
        self.perform_layout_calculation(to_rebuild, Action::CalculateLayoutInputVertical)?;
        self.perform_layout_control(to_rebuild, Action::SetLayoutVertical)
    }

    /// port: LayoutRebuilder.StripDisabledBehavioursFromList
    fn strip_disabled(&self, list: Vec<CompId>) -> Vec<CompId> {
        list.into_iter().filter(|&c| self.is_active_and_enabled(c)).collect()
    }

    /// port: LayoutRebuilder.PerformLayoutControl
    fn perform_layout_control(&mut self, rect: NodeId, action: Action) -> Result<(), LayoutException> {
        let list = self.strip_disabled(self.components_where(rect, Kind::is_layout_controller));
        if list.is_empty() {
            return Ok(());
        }
        for self_controllers in [true, false] {
            for &c in &list {
                let kind = &self.comp(c).kind;
                // A ScrollRect does not lay out the rect that is its own content.
                if kind.is_self_controller() == self_controllers && !matches!(kind, Kind::ScrollRect(s) if s.content == Some(rect)) {
                    self.act(c, action)?;
                }
            }
        }
        let mut k = 0;
        while k < self.nodes[rect].children.len() {
            self.perform_layout_control(self.nodes[rect].children[k], action)?;
            k += 1;
        }
        Ok(())
    }

    /// port: LayoutRebuilder.PerformLayoutCalculation
    fn perform_layout_calculation(&mut self, rect: NodeId, action: Action) -> Result<(), LayoutException> {
        let list = self.strip_disabled(self.components_where(rect, Kind::is_layout_element));
        if !list.is_empty() || self.nodes[rect].components.iter().any(|c| c.kind.is_layout_group()) {
            let mut i = 0;
            while i < self.nodes[rect].children.len() {
                self.perform_layout_calculation(self.nodes[rect].children[i], action)?;
                i += 1;
            }
            for c in list {
                self.act(c, action)?;
            }
        }
        Ok(())
    }

    /// The `ILayoutElement` / `ILayoutController` call a Rebuild lambda makes.
    /// port: HorizontalLayoutGroup.CalculateLayoutInputHorizontal
    /// port: HorizontalLayoutGroup.CalculateLayoutInputVertical
    /// port: HorizontalLayoutGroup.SetLayoutHorizontal
    /// port: HorizontalLayoutGroup.SetLayoutVertical
    /// port: VerticalLayoutGroup.CalculateLayoutInputHorizontal
    /// port: VerticalLayoutGroup.CalculateLayoutInputVertical
    /// port: VerticalLayoutGroup.SetLayoutHorizontal
    /// port: VerticalLayoutGroup.SetLayoutVertical
    /// port: GridLayoutGroup.SetLayoutHorizontal
    /// port: GridLayoutGroup.SetLayoutVertical
    /// port: ContentSizeFitter.SetLayoutHorizontal
    /// port: ContentSizeFitter.SetLayoutVertical
    fn act(&mut self, c: CompId, action: Action) -> Result<(), LayoutException> {
        let vertical = match &self.comp(c).kind {
            Kind::Group(g) => match g.kind {
                GroupKind::HorizontalOrVertical(hv) => Some(hv.is_vertical),
                GroupKind::Grid(_) => None,
            },
            // LayoutElement's inputs and AspectRatioFitter's SetLayout* are empty.
            // RustButton's inputs forward to its text's, which the stand-in leaves empty.
            // An Image's inputs are empty too.
            Kind::LayoutElement(_) | Kind::AspectRatioFitter(_) | Kind::RustControl(_) | Kind::Graphic(_) => return Ok(()),
            Kind::RustLayoutOrder(_) | Kind::Slider(_) | Kind::Scrollbar(_) | Kind::Toggle(_) | Kind::ToggleGroup(_) | Kind::Canvas(_) | Kind::CanvasGroup(_) | Kind::MeshEffect(_) | Kind::RectMask2D(_) | Kind::Mask(_) | Kind::Selectable(_) | Kind::Text(_) | Kind::UiGradient(_) | Kind::RustStyler(_) | Kind::EventSystem(_) | Kind::SelectProbe(_) => {
                panic!("component {c:?} takes no part in layout")
            }
            Kind::ScrollRect(_) => {
                return match action {
                    Action::SetLayoutHorizontal => self.scroll_set_layout_horizontal(c),
                    Action::SetLayoutVertical => {
                        self.scroll_set_layout_vertical(c);
                        Ok(())
                    }
                    _ => Ok(()),
                };
            }
            Kind::RustLayout(_) => {
                return match action {
                    Action::SetLayoutHorizontal | Action::SetLayoutVertical => self.rust_layout_do_layout(c),
                    _ => Ok(()),
                };
            }
            Kind::ContentSizeFitter(_) => {
                match action {
                    Action::SetLayoutHorizontal => self.handle_self_fitting_along_axis(c, 0),
                    Action::SetLayoutVertical => self.handle_self_fitting_along_axis(c, 1),
                    _ => {}
                }
                return Ok(());
            }
        };
        match (action, vertical) {
            (Action::CalculateLayoutInputHorizontal, Some(is_vertical)) => {
                self.group_calculate_layout_input_horizontal(c);
                self.calc_along_axis(c, 0, is_vertical);
            }
            (Action::CalculateLayoutInputVertical, Some(is_vertical)) => self.calc_along_axis(c, 1, is_vertical),
            (Action::SetLayoutHorizontal, Some(is_vertical)) => self.set_children_along_axis(c, 0, is_vertical),
            (Action::SetLayoutVertical, Some(is_vertical)) => self.set_children_along_axis(c, 1, is_vertical),
            (Action::CalculateLayoutInputHorizontal, None) => self.grid_calculate_layout_input_horizontal(c),
            (Action::CalculateLayoutInputVertical, None) => self.grid_calculate_layout_input_vertical(c),
            (Action::SetLayoutHorizontal, None) => self.set_cells_along_axis(c, 0)?,
            (Action::SetLayoutVertical, None) => self.set_cells_along_axis(c, 1)?,
        }
        Ok(())
    }

    /// `ILayoutController.SetLayoutHorizontal` called outside a rebuild.
    pub(crate) fn set_layout_horizontal(&mut self, c: CompId) -> Result<(), LayoutException> {
        self.act(c, Action::SetLayoutHorizontal)
    }

    /// `ILayoutController.SetLayoutVertical` called outside a rebuild.
    pub(crate) fn set_layout_vertical(&mut self, c: CompId) -> Result<(), LayoutException> {
        self.act(c, Action::SetLayoutVertical)
    }

    /// port: LayoutRebuilder.MarkLayoutForRebuild
    pub fn mark_layout_for_rebuild(&mut self, rect: NodeId) {
        let mut flag = true;
        let mut rect_transform = rect;
        let mut rect_transform2 = self.nodes[rect_transform].parent;
        while let Some(parent) = rect_transform2.filter(|_| flag) {
            flag = false;
            if self.components_where(parent, Kind::is_layout_group).into_iter().any(|c| self.is_active_and_enabled(c)) {
                flag = true;
                rect_transform = parent;
            }
            rect_transform2 = self.nodes[parent].parent;
        }
        if rect_transform == rect && !self.valid_controller(rect_transform) {
            return;
        }
        self.mark_layout_root_for_rebuild(rect_transform);
    }

    /// port: LayoutRebuilder.ValidController
    fn valid_controller(&self, layout_root: NodeId) -> bool {
        self.components_where(layout_root, Kind::is_layout_controller).into_iter().any(|c| self.is_active_and_enabled(c))
    }

    /// port: LayoutRebuilder.MarkLayoutRootForRebuild
    fn mark_layout_root_for_rebuild(&mut self, controller: NodeId) {
        self.register_canvas_element_for_layout_rebuild(CanvasElement::Rebuilder(controller));
    }

    /// port: CanvasUpdateRegistry.InternalRegisterCanvasElementForLayoutRebuild
    pub(crate) fn register_canvas_element_for_layout_rebuild(&mut self, element: CanvasElement) {
        if !self.layout_rebuild_queue.contains(&element) {
            self.layout_rebuild_queue.push(element);
        }
    }

    /// port: CanvasUpdateRegistry.InternalUnRegisterCanvasElementForLayoutRebuild
    /// port: IndexedSet`1.RemoveAt — every item is enabled here: the last one takes the removed one's place.
    pub(crate) fn unregister_canvas_element_for_rebuild(&mut self, element: CanvasElement) {
        if self.performing_layout_update {
            self.logged_exceptions += 1;
            return;
        }
        if let Some(index) = self.layout_rebuild_queue.iter().position(|&e| e == element) {
            self.layout_rebuild_queue.swap_remove(index);
        }
    }

    /// port: CanvasUpdateRegistry.PerformUpdate — a rebuilder queued while the layout loop runs joins it.
    pub(crate) fn perform_update(&mut self) {
        self.performing_layout_update = true;
        let mut queue = std::mem::take(&mut self.layout_rebuild_queue);
        // port: CanvasUpdateRegistry.SortLayoutList
        dotnet_sort::sort_by(&mut queue, |&x, &y| self.parent_count(x.transform()).cmp(&self.parent_count(y.transform())));
        self.layout_rebuild_queue = queue;
        for i in 0..=2 {
            let mut j = 0;
            while j < self.layout_rebuild_queue.len() {
                match self.layout_rebuild_queue[j] {
                    CanvasElement::Rebuilder(to_rebuild) => {
                        if i == 1 && self.rebuild(to_rebuild).is_err() {
                            self.logged_exceptions += 1;
                        }
                    }
                    CanvasElement::ScrollRect(c) => self.scroll_rebuild(c, i),
                }
                j += 1;
            }
        }
        self.layout_rebuild_queue.clear();
        self.performing_layout_update = false;
        self.clipper_registry_cull();
        self.perform_graphic_update();
    }
}
