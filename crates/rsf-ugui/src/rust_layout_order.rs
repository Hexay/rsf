//! Rust.UI's RustLayoutOrder: puts the listed children first, in list order, each time it is enabled.

use crate::tree::{CompId, Kind, NodeId, Ui};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RustLayoutOrder {
    /// `None` = an unassigned slot; it still takes up its index.
    pub order: Vec<Option<NodeId>>,
    pub(crate) rust_layout: Option<CompId>,
}

impl Ui {
    fn rust_layout_order_mut(&mut self, c: CompId) -> &mut RustLayoutOrder {
        match &mut self.comp_mut(c).kind {
            Kind::RustLayoutOrder(order) => order,
            _ => panic!("component {c:?} is not a RustLayoutOrder"),
        }
    }

    /// port: RustLayoutOrder.OnEnable
    pub(crate) fn rust_layout_order_on_enable(&mut self, c: CompId) {
        self.apply_order(c);
        // Looked up after the first ApplyOrder: that one never reaches DoLayout.
        let rust_layout = self.nodes[c.node].components.iter().position(|x| matches!(x.kind, Kind::RustLayout(_))).map(|index| CompId { node: c.node, index });
        self.rust_layout_order_mut(c).rust_layout = rust_layout;
    }

    /// port: RustLayoutOrder.ApplyOrder
    fn apply_order(&mut self, c: CompId) {
        let RustLayoutOrder { order, rust_layout } = self.rust_layout_order_mut(c).clone();
        for (i, rect_transform) in order.into_iter().enumerate() {
            if let Some(rect_transform) = rect_transform.filter(|&r| self.nodes[r].parent == Some(c.node)) {
                self.set_sibling_index(rect_transform, i as i32);
            }
        }
        if let Some(rust_layout) = rust_layout {
            // Unity logs what a message throws and goes on.
            self.logged_exceptions += u32::from(self.rust_layout_do_layout(rust_layout).is_err());
        }
    }
}
