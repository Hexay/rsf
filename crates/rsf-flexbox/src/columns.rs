//! FlexColumnsElement: children dealt into columns (fixed count or by minimum width).
// Vanilla's own counters, kept so the port reads against the decompile.
#![allow(clippy::explicit_counter_loop)]

use rsf_unity::{cast, mathf};

use crate::base::calculate_length_value;
use crate::style::FlexPadding;
use crate::tree::{Kind, NodeId, Tree, Vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColumnParameters {
    pub height: f32,
    pub offset: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlexColumnsElement {
    pub padding: FlexPadding,
    pub horizontal_spacing: f32,
    pub vertical_spacing: f32,
    pub fixed_column_count: bool,
    pub column_count: i32,
    pub column_min_width: i32,
    pub vertical_fill: bool,
    pub calculated_column_count: i32,
    pub calculated_row_count: i32,
    pub column_params: Vec<ColumnParameters>,
}

impl Default for FlexColumnsElement {
    fn default() -> Self {
        Self {
            padding: FlexPadding::default(),
            horizontal_spacing: 0.0,
            vertical_spacing: 0.0,
            fixed_column_count: false,
            column_count: 1,
            column_min_width: 100,
            vertical_fill: false,
            calculated_column_count: 0,
            calculated_row_count: 0,
            column_params: Vec::new(),
        }
    }
}

impl FlexColumnsElement {
    /// port: FlexColumnsElement.EnsureColumnParamsSize
    fn ensure_column_params_size(&mut self) {
        if (self.column_params.len() as i32) < self.calculated_column_count {
            self.column_params.resize(self.calculated_column_count as usize, ColumnParameters::default());
        }
    }
}

impl Tree {
    fn columns(&self, id: NodeId) -> &FlexColumnsElement {
        match &self.flex(id).kind {
            Kind::Columns(_, col) => col,
            _ => panic!("node {id} is not a FlexColumnsElement"),
        }
    }

    fn columns_mut(&mut self, id: NodeId) -> &mut FlexColumnsElement {
        match self.kind_mut(id) {
            Kind::Columns(_, col) => col,
            _ => panic!("node {id} is not a FlexColumnsElement"),
        }
    }

    /// port: FlexColumnsElement.MeasureHorizontalImpl
    pub(crate) fn columns_measure_horizontal_impl(&mut self, id: NodeId) {
        let col = self.columns(id).clone();
        let children = self.base(id).children.clone();
        let mut num = 0.0f32;
        if col.fixed_column_count && col.column_count > 0 {
            let num2 = mathf::min_int(col.column_count, children.len() as i32);
            let num3 = if col.vertical_fill { mathf::max_int(cast::f32_i32(mathf::ceil(children.len() as f32 / num2 as f32)), 1) } else { 0 };
            let mut span = vec![0.0f32; num2 as usize];
            let mut num4 = 0;
            let mut num5 = 0;
            for &child in &children {
                if self.is_dirty(child) {
                    self.measure_horizontal(child);
                }
                let (scale_x, _) = self.get_scale(child);
                let (preferred_width, _) = self.get_preferred_size(child);
                let index = (if col.vertical_fill { num5 / num3 } else { num4 }) as usize;
                span[index] = mathf::max(span[index], preferred_width * scale_x);
                num4 += 1;
                if num4 >= num2 {
                    num4 = 0;
                }
                num5 += 1;
            }
            let mut flag = true;
            for width in span {
                let num6 = if flag { 0.0 } else { col.horizontal_spacing };
                num += width + num6;
                flag = false;
            }
        } else {
            let mut flag2 = true;
            for &child2 in &children {
                if self.is_dirty(child2) {
                    self.measure_horizontal(child2);
                }
                let (scale_x2, _) = self.get_scale(child2);
                let (preferred_width2, _) = self.get_preferred_size(child2);
                let num7 = if flag2 { 0.0 } else { col.horizontal_spacing };
                num += preferred_width2 * scale_x2 + num7;
                flag2 = false;
            }
        }
        let item = self.item(id);
        let b = item.basis.pixels_or(0.0);
        let a = item.min_width.pixels_or(0.0);
        let max = item.max_width.pixels_or(f32::INFINITY);
        let num8 = col.padding.left + col.padding.right;
        self.base_mut(id).pref_width = mathf::clamp(num + num8, mathf::max(a, b), max);
    }

    /// port: FlexColumnsElement.LayoutHorizontalImpl
    pub(crate) fn columns_layout_horizontal_impl(&mut self, id: NodeId, max_width: f32, _max_height: f32) {
        let children = self.base(id).children.clone();
        let col = self.columns_mut(id);
        let padding = col.padding;
        let horizontal_spacing = col.horizontal_spacing;
        let vertical_fill = col.vertical_fill;
        let num = max_width - padding.left - padding.right;
        col.calculated_column_count = if col.fixed_column_count {
            col.column_count
        } else {
            mathf::max_int(mathf::floor_to_int((num + horizontal_spacing) / (col.column_min_width as f32 + horizontal_spacing)), 1)
        };
        if vertical_fill {
            col.calculated_row_count =
                if children.is_empty() { 1 } else { mathf::max_int(cast::f32_i32(mathf::ceil(children.len() as f32 / col.calculated_column_count as f32)), 1) };
        }
        let calculated_column_count = col.calculated_column_count;
        let calculated_row_count = col.calculated_row_count;
        let num2 = mathf::max_int(calculated_column_count - 1, 0);
        let num3 = (num - horizontal_spacing * num2 as f32) / calculated_column_count as f32;
        let mut num4 = 0;
        let mut num5 = 0;
        let mut num6 = 0.0f32;
        let mut num7 = -1;
        for child in children {
            let num8 = if vertical_fill { num5 / calculated_row_count } else { num4 };
            if !vertical_fill {
                if num4 <= num7 {
                    num6 = 0.0;
                }
                num7 = num4;
            }
            let (scale_x, _) = self.get_scale(child);
            let item = self.item(child);
            let min = calculate_length_value(item.min_width, num, 0.0);
            let max = calculate_length_value(item.max_width, num, f32::INFINITY);
            let num9 = mathf::clamp(num3, min, max);
            self.layout_horizontal(child, num9, f32::INFINITY);
            let size_delta = self.nodes[child].rt.size_delta;
            self.set_size_delta(child, Vec2::new(num9, size_delta.y));
            let rect_transform = &mut self.nodes[child].rt;
            let anchored_position = rect_transform.anchored_position;
            let x = if vertical_fill { padding.left + num8 as f32 * (num3 + horizontal_spacing) } else { padding.left + num6 };
            rect_transform.anchored_position = Vec2::new(x, anchored_position.y);
            if !vertical_fill {
                num6 += num9 * scale_x + horizontal_spacing;
            }
            num4 += 1;
            if num4 >= calculated_column_count {
                num4 = 0;
            }
            num5 += 1;
        }
    }

    /// port: FlexColumnsElement.MeasureVerticalImpl
    pub(crate) fn columns_measure_vertical_impl(&mut self, id: NodeId) {
        let children = self.base(id).children.clone();
        let col = self.columns_mut(id);
        col.ensure_column_params_size();
        let calculated_column_count = col.calculated_column_count;
        let calculated_row_count = col.calculated_row_count;
        let vertical_fill = col.vertical_fill;
        let vertical_spacing = col.vertical_spacing;
        let padding = col.padding;
        let mut column_params = std::mem::take(&mut col.column_params);
        for params in column_params.iter_mut().take(calculated_column_count as usize) {
            params.height = 0.0;
        }
        let mut span = vec![true; calculated_column_count as usize];
        let mut num = 0;
        let mut num2 = 0;
        for child in children {
            if self.is_dirty(child) {
                self.measure_vertical(child);
            }
            let (_, scale_y) = self.get_scale(child);
            let (_, preferred_height) = self.get_preferred_size(child);
            let num3 = (if vertical_fill { num2 / calculated_row_count } else { num }) as usize;
            let num4 = if span[num3] { 0.0 } else { vertical_spacing };
            column_params[num3].height += preferred_height * scale_y + num4;
            span[num3] = false;
            num += 1;
            if num >= calculated_column_count {
                num = 0;
            }
            num2 += 1;
        }
        let item = self.item(id);
        let b = item.basis.pixels_or(0.0);
        let a = item.min_height.pixels_or(0.0);
        let max = item.max_height.pixels_or(f32::INFINITY);
        let mut num5 = 0.0f32;
        for params in column_params.iter().take(calculated_column_count as usize) {
            let height = params.height;
            if height > num5 {
                num5 = height;
            }
        }
        let num6 = padding.top + padding.bottom;
        self.columns_mut(id).column_params = column_params;
        self.base_mut(id).pref_height = mathf::clamp(num5 + num6, mathf::max(a, b), max);
    }

    /// port: FlexColumnsElement.LayoutVerticalImpl
    pub(crate) fn columns_layout_vertical_impl(&mut self, id: NodeId, _max_width: f32, max_height: f32) {
        let children = self.base(id).children.clone();
        let col = self.columns_mut(id);
        let padding = col.padding;
        let fill_value = max_height - padding.top - padding.bottom;
        col.ensure_column_params_size();
        let calculated_column_count = col.calculated_column_count;
        let calculated_row_count = col.calculated_row_count;
        let vertical_fill = col.vertical_fill;
        let vertical_spacing = col.vertical_spacing;
        let mut column_params = std::mem::take(&mut col.column_params);
        for params in column_params.iter_mut().take(calculated_column_count as usize) {
            params.offset = 0.0;
        }
        let mut num = 0;
        let mut num2 = 0;
        for child in children {
            let num3 = (if vertical_fill { num2 / calculated_row_count } else { num }) as usize;
            let reference = &mut column_params[num3];
            let (_, scale_y) = self.get_scale(child);
            let item = self.item(child);
            let min = calculate_length_value(item.min_height, fill_value, 0.0);
            let max = calculate_length_value(item.max_height, fill_value, f32::INFINITY);
            let (_, preferred_height) = self.get_preferred_size(child);
            let num4 = mathf::clamp(preferred_height, min, max);
            self.layout_vertical(child, f32::INFINITY, num4);
            let size_delta = self.nodes[child].rt.size_delta;
            self.set_size_delta(child, Vec2::new(size_delta.x, num4));
            let rect_transform = &mut self.nodes[child].rt;
            rect_transform.anchored_position = Vec2::new(rect_transform.anchored_position.x, -(padding.top + reference.offset));
            reference.offset += num4 * scale_y + vertical_spacing;
            num += 1;
            if num >= calculated_column_count {
                num = 0;
            }
            num2 += 1;
        }
        self.columns_mut(id).column_params = column_params;
    }
}
