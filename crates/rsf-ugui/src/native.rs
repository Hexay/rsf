//! Unity's native side as layout sees it: the RectTransform rect, who hears about a change, the
//! activation messages and one frame of the player loop. A MODEL, mirrored from tools/uioracle/native
//! (`RectModel`, `World`); no DLL judges it. Rules and open questions: docs/client/UI-PORT.md § Native model.

use crate::tree::{CompId, Component, Kind, NodeId, Rect, Routine, Ui, Vec2};
use crate::writes::Write;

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
        self.write(|| Write::AnchorMin(id, value));
        self.nodes[id].rt.anchor_min = value;
        self.update_rect(id);
    }

    pub fn set_anchor_max(&mut self, id: NodeId, value: Vec2) {
        self.write(|| Write::AnchorMax(id, value));
        self.nodes[id].rt.anchor_max = value;
        self.update_rect(id);
    }

    pub fn set_pivot(&mut self, id: NodeId, value: Vec2) {
        self.nodes[id].rt.pivot = value;
        self.update_rect(id);
    }

    pub fn set_size_delta(&mut self, id: NodeId, value: Vec2) {
        self.write(|| Write::SizeDelta(id, value));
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

    /// `GameObject.AddComponent` at run time: on a live, active object the component wakes at once.
    pub(crate) fn add_component(&mut self, node: NodeId, component: Component) -> CompId {
        self.clip_note_component(node, &component);
        self.nodes[node].components.push(component);
        let c = CompId { node, index: self.nodes[node].components.len() - 1 };
        if self.nodes[node].live && self.active_in_hierarchy(node) {
            self.enable(c);
        }
        c
    }

    fn enable(&mut self, c: CompId) {
        if !self.comp(c).awake {
            self.comp_mut(c).awake = true;
            self.awake(c);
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
        self.coroutines.retain(|(owner, ..)| owner.node != id);
        self.input.click_repeats.retain(|(owner, _)| owner.node != id);
        for child in self.nodes[id].children.clone() {
            if self.nodes[child].active_self {
                self.deactivate_object(child);
            }
        }
    }

    /// `GameObject.SetActive`
    pub fn set_active(&mut self, id: NodeId, value: bool) {
        self.write(|| Write::Active(id, value));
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
        if let Kind::CanvasGroup(_) = self.comp(c).kind {
            return self.canvas_group_changed(c.node);
        }
        if value { self.enable(c) } else { self.disable(c) }
    }

    /// One player-loop frame: Start, the coroutines waiting on `yield return null`, LateUpdate (pre-order
    /// over the roots, components in order), the canvas update, the routines waiting on WaitForEndOfFrame.
    pub fn frame(&mut self) {
        for c in std::mem::take(&mut self.pending_start) {
            if self.comp(c).started || !self.comp(c).on_enable_called {
                continue;
            }
            self.comp_mut(c).started = true;
            self.start(c);
        }
        self.lean_tween_frame();
        self.stopped_routines.clear();
        for (owner, id, mut routine) in std::mem::take(&mut self.coroutines) {
            if self.stopped_routines.contains(&id) {
                continue;
            }
            let parked = match &mut routine {
                Routine::DelayedSetDirty(rect_transform) => {
                    self.mark_layout_for_rebuild(*rect_transform);
                    false
                }
                Routine::ColorTween(tween) => self.color_tween_step(owner, tween),
                Routine::FinishSubmit { fade_time, elapsed_time } => self.button_finish_submit_step(owner, fade_time, elapsed_time),
                Routine::ToggleAnimate(animation) => self.rust_toggle_animate_step(owner, animation),
            };
            if parked {
                self.coroutines.push((owner, id, routine));
            }
        }
        let mut late = Vec::new();
        let mut stack: Vec<NodeId> = (0..self.nodes.len()).rev().filter(|&id| self.nodes[id].parent.is_none()).collect();
        while let Some(id) = stack.pop() {
            late.extend((0..self.nodes[id].components.len()).map(|index| CompId { node: id, index }));
            stack.extend(self.nodes[id].children.iter().rev());
        }
        for c in late {
            if self.comp(c).on_enable_called && self.comp(c).started {
                self.late_update(c);
            }
        }
        self.perform_update();
        self.step_end_of_frame();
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
        let id = self.next_routine_id();
        self.coroutines.push((owner, id, Routine::DelayedSetDirty(rect_transform)));
    }

    pub(crate) fn next_routine_id(&mut self) -> u64 {
        self.routine_ids += 1;
        self.routine_ids
    }

    /// `MonoBehaviour.StopCoroutine(routine)`: also reaches a routine the running frame has not stepped yet.
    pub(crate) fn stop_coroutine(&mut self, id: u64) {
        self.coroutines.retain(|&(_, parked, _)| parked != id);
        self.stopped_routines.push(id);
    }
}
