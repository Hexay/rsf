//! Unity's native side as layout sees it: the RectTransform rect, who hears about a change, the
//! activation messages and one frame of the player loop. A MODEL, mirrored from tools/uioracle/native
//! (`RectModel`, `World`); no DLL judges it. Rules and open questions: docs/client/UI-PORT.md § Native model.

use crate::tree::{CompId, Kind, NodeId, Rect, Ui, Vec2};

impl Ui {
    pub(crate) fn compute_rect(&self, id: NodeId) -> Rect {
        let ps = self.parent_size(id);
        let rt = &self.nodes[id].rt;
        let width = rt.size_delta[0] + ps[0] * (rt.anchor_max[0] - rt.anchor_min[0]);
        let height = rt.size_delta[1] + ps[1] * (rt.anchor_max[1] - rt.anchor_min[1]);
        Rect { x: (0.0 - rt.pivot[0]) * width, y: (0.0 - rt.pivot[1]) * height, width, height }
    }

    /// Inside every rect-affecting setter: own components, then the parent that asked, then the children.
    pub(crate) fn update_rect(&mut self, id: NodeId) {
        let rect = self.compute_rect(id);
        let old = self.nodes[id].rt.rect;
        // Bit compare: see RectModel.Update.
        if [rect.x, rect.y, rect.width, rect.height].map(f32::to_bits) == [old.x, old.y, old.width, old.height].map(f32::to_bits) {
            return;
        }
        self.nodes[id].rt.rect = rect;
        if self.nodes[id].live && self.active_in_hierarchy(id) {
            for index in 0..self.nodes[id].components.len() {
                if self.nodes[id].components[index].awake {
                    self.on_rect_transform_dimensions_change(CompId { node: id, index });
                }
            }
            if let Some(p) = self.nodes[id].parent.filter(|&p| self.nodes[p].rt.send_child_dimensions_change) {
                for index in 0..self.nodes[p].components.len() {
                    if self.nodes[p].components[index].awake {
                        self.on_child_rect_transform_dimensions_change(CompId { node: p, index });
                    }
                }
            }
        }
        for child in self.nodes[id].children.clone() {
            self.update_rect(child);
        }
    }

    pub fn set_anchor_min(&mut self, id: NodeId, value: Vec2) {
        self.nodes[id].rt.anchor_min = value;
        self.update_rect(id);
    }

    pub fn set_anchor_max(&mut self, id: NodeId, value: Vec2) {
        self.nodes[id].rt.anchor_max = value;
        self.update_rect(id);
    }

    pub fn set_pivot(&mut self, id: NodeId, value: Vec2) {
        self.nodes[id].rt.pivot = value;
        self.update_rect(id);
    }

    pub fn set_size_delta(&mut self, id: NodeId, value: Vec2) {
        self.nodes[id].rt.size_delta = value;
        self.update_rect(id);
    }

    pub fn set_anchored_position(&mut self, id: NodeId, value: Vec2) {
        self.nodes[id].rt.anchored_position = value;
    }

    /// A loaded hierarchy comes alive: per object, parents first, Awake then OnEnable per component.
    pub fn activate(&mut self, root: NodeId) {
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            self.nodes[id].live = true;
            stack.extend(self.nodes[id].children.iter());
        }
        self.activate_object(root);
    }

    pub(crate) fn activate_object(&mut self, id: NodeId) {
        if !self.active_in_hierarchy(id) {
            return;
        }
        for index in 0..self.nodes[id].components.len() {
            self.enable(CompId { node: id, index });
        }
        for child in self.nodes[id].children.clone() {
            self.activate_object(child);
        }
    }

    fn enable(&mut self, c: CompId) {
        if !self.comp(c).awake {
            self.comp_mut(c).awake = true;
            if let Kind::RustLayout(_) = self.comp(c).kind {
                self.rust_layout_awake(c);
            }
        }
        let comp = self.comp_mut(c);
        if !comp.enabled || comp.on_enable_called {
            return;
        }
        comp.on_enable_called = true;
        self.on_enable(c);
        if !self.comp(c).started {
            self.pending_start.push(c);
        }
    }

    fn disable(&mut self, c: CompId) {
        if !self.comp(c).on_enable_called {
            return;
        }
        self.comp_mut(c).on_enable_called = false;
        self.on_disable(c);
    }

    pub(crate) fn deactivate_object(&mut self, id: NodeId) {
        for index in 0..self.nodes[id].components.len() {
            self.disable(CompId { node: id, index });
        }
        self.coroutines.retain(|(owner, _)| owner.node != id);
        for child in self.nodes[id].children.clone() {
            if self.nodes[child].active_self {
                self.deactivate_object(child);
            }
        }
    }

    /// `GameObject.SetActive`
    pub fn set_active(&mut self, id: NodeId, value: bool) {
        if self.nodes[id].active_self == value {
            return;
        }
        if !self.nodes[id].live {
            self.nodes[id].active_self = value;
            return;
        }
        let was = self.active_in_hierarchy(id);
        self.nodes[id].active_self = value;
        let now = self.active_in_hierarchy(id);
        if !was && now {
            self.activate_object(id);
        } else if was && !now {
            self.deactivate_object(id);
        }
    }

    /// `Behaviour.enabled = value`
    pub fn set_enabled(&mut self, c: CompId, value: bool) {
        if self.comp(c).enabled == value {
            return;
        }
        self.comp_mut(c).enabled = value;
        if !self.nodes[c.node].live || !self.active_in_hierarchy(c.node) {
            return;
        }
        if value { self.enable(c) } else { self.disable(c) }
    }

    /// One player-loop frame: Start, the coroutines waiting on `yield return null`, the canvas update.
    pub fn frame(&mut self) {
        for c in std::mem::take(&mut self.pending_start) {
            if self.comp(c).started || !self.comp(c).on_enable_called {
                continue;
            }
            self.comp_mut(c).started = true;
            self.start(c);
        }
        for (_, rect_transform) in std::mem::take(&mut self.coroutines) {
            self.mark_layout_for_rebuild(rect_transform);
        }
        self.perform_update();
    }

    fn on_enable(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::LayoutElement(_) => self.element_set_dirty(c),
            Kind::Group(_) => self.group_on_enable(c),
            // Unity logs what a message throws and goes on.
            Kind::RustLayout(_) => self.logged_exceptions += u32::from(self.rust_layout_do_layout(c).is_err()),
            Kind::ContentSizeFitter(_) => self.fitter_set_dirty(c),
            Kind::AspectRatioFitter(_) => self.aspect_note_parent_and_update_rect(c),
            Kind::RustLayoutOrder(_) => self.rust_layout_order_on_enable(c),
        }
    }

    /// port: ContentSizeFitter.OnDisable
    /// port: AspectRatioFitter.OnDisable
    fn on_disable(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::LayoutElement(_) => self.element_set_dirty(c),
            Kind::Group(_) => self.group_on_disable(c),
            Kind::RustLayout(_) | Kind::RustLayoutOrder(_) => {}
            Kind::ContentSizeFitter(_) | Kind::AspectRatioFitter(_) => self.mark_layout_for_rebuild(c.node),
        }
    }

    fn start(&mut self, c: CompId) {
        if let Kind::AspectRatioFitter(_) = self.comp(c).kind {
            self.aspect_start(c);
        }
    }

    /// port: ContentSizeFitter.OnRectTransformDimensionsChange
    /// port: AspectRatioFitter.OnRectTransformDimensionsChange
    fn on_rect_transform_dimensions_change(&mut self, c: CompId) {
        match self.comp(c).kind {
            Kind::LayoutElement(_) | Kind::RustLayoutOrder(_) => {}
            Kind::Group(_) => self.group_on_rect_transform_dimensions_change(c),
            Kind::RustLayout(_) => self.rust_layout_set_dirty(c),
            Kind::ContentSizeFitter(_) => self.fitter_set_dirty(c),
            Kind::AspectRatioFitter(_) => self.aspect_update_rect(c),
        }
    }

    fn on_child_rect_transform_dimensions_change(&mut self, c: CompId) {
        if let Kind::Group(_) = self.comp(c).kind {
            self.group_on_child_rect_transform_dimensions_change(c);
        }
    }

    /// `GetComponentInParent(type)`: self first, then each ancestor; inactive objects are skipped, disabled components are not.
    pub(crate) fn component_in_parent(&self, node: NodeId, of: fn(&Kind) -> bool) -> Option<CompId> {
        let mut at = Some(node);
        while let Some(n) = at {
            if self.active_in_hierarchy(n)
                && let Some(&found) = self.components_where(n, of).first()
            {
                return Some(found);
            }
            at = self.nodes[n].parent;
        }
        None
    }

    /// `MonoBehaviour.StartCoroutine(DelayedSetDirty(rectTransform))`: runs to its `yield return null` at once.
    pub(crate) fn start_delayed_set_dirty(&mut self, owner: CompId, rect_transform: NodeId) {
        self.coroutines.push((owner, rect_transform));
    }
}
