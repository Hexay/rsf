//! GridLayoutGroup.

use rsf_unity::mathf;

use crate::group::GroupKind;
use crate::rebuild::LayoutException;
use crate::tree::{CompId, Ui, Vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Constraint {
    #[default]
    Flexible,
    FixedColumnCount,
    FixedRowCount,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayoutGroup {
    /// `Corner`: 0 UpperLeft, 1 UpperRight, 2 LowerLeft, 3 LowerRight.
    pub start_corner: i32,
    /// `Axis.Horizontal`
    pub start_axis_horizontal: bool,
    pub cell_size: Vec2,
    pub spacing: Vec2,
    pub constraint: Constraint,
    pub constraint_count: i32,
}

impl Default for GridLayoutGroup {
    fn default() -> Self {
        Self { start_corner: 0, start_axis_horizontal: true, cell_size: [100.0; 2], spacing: [0.0; 2], constraint: Constraint::Flexible, constraint_count: 2 }
    }
}

/// C#'s `/` and `%` on ints throw DivideByZeroException; PerformUpdate catches it.
fn div(a: i32, b: i32) -> Result<i32, LayoutException> {
    a.checked_div(b).ok_or(LayoutException::DivideByZero)
}

fn rem(a: i32, b: i32) -> Result<i32, LayoutException> {
    a.checked_rem(b).ok_or(LayoutException::DivideByZero)
}

impl Ui {
    fn grid(&self, c: CompId) -> GridLayoutGroup {
        match self.group(c).kind {
            GroupKind::Grid(grid) => grid,
            GroupKind::HorizontalOrVertical(_) => panic!("component {c:?} is not a GridLayoutGroup"),
        }
    }

    /// port: GridLayoutGroup.CalculateLayoutInputHorizontal
    pub(crate) fn grid_calculate_layout_input_horizontal(&mut self, c: CompId) {
        self.group_calculate_layout_input_horizontal(c);
        let grid = self.grid(c);
        let count = self.group(c).rect_children.len() as i32;
        let (num, num2);
        if grid.constraint == Constraint::FixedColumnCount {
            num2 = grid.constraint_count;
            num = num2;
        } else if grid.constraint == Constraint::FixedRowCount {
            num2 = mathf::ceil_to_int(count as f32 / grid.constraint_count as f32 - 0.001);
            num = num2;
        } else {
            num = 1;
            num2 = mathf::ceil_to_int(mathf::sqrt(count as f32));
        }
        let horizontal = self.group(c).padding.horizontal() as f32;
        let (cell_size, spacing) = (grid.cell_size, grid.spacing);
        self.group_mut(c).set_layout_input_for_axis(
            horizontal + (cell_size[0] + spacing[0]) * num as f32 - spacing[0],
            horizontal + (cell_size[0] + spacing[0]) * num2 as f32 - spacing[0],
            -1.0,
            0,
        );
    }

    /// port: GridLayoutGroup.CalculateLayoutInputVertical
    pub(crate) fn grid_calculate_layout_input_vertical(&mut self, c: CompId) {
        let grid = self.grid(c);
        let padding = self.group(c).padding;
        let count = self.group(c).rect_children.len() as i32;
        let (cell_size, spacing) = (grid.cell_size, grid.spacing);
        let num = if grid.constraint == Constraint::FixedColumnCount {
            mathf::ceil_to_int(count as f32 / grid.constraint_count as f32 - 0.001)
        } else if grid.constraint == Constraint::FixedRowCount {
            grid.constraint_count
        } else {
            let width = self.rect(c.node).width;
            let num2 = mathf::max_int(1, mathf::floor_to_int((width - padding.horizontal() as f32 + spacing[0] + 0.001) / (cell_size[0] + spacing[0])));
            mathf::ceil_to_int(count as f32 / num2 as f32)
        };
        let num3 = padding.vertical() as f32 + (cell_size[1] + spacing[1]) * num as f32 - spacing[1];
        self.group_mut(c).set_layout_input_for_axis(num3, num3, -1.0, 1);
    }

    /// port: GridLayoutGroup.SetCellsAlongAxis
    pub(crate) fn set_cells_along_axis(&mut self, c: CompId, axis: usize) -> Result<(), LayoutException> {
        let grid = self.grid(c);
        let padding = self.group(c).padding;
        let rect_children = self.group(c).rect_children.clone();
        let count = rect_children.len() as i32;
        let (cell_size, spacing) = (grid.cell_size, grid.spacing);
        if axis == 0 {
            for &rect_transform in &rect_children {
                self.set_anchor_min(rect_transform, [0.0, 1.0]);
                self.set_anchor_max(rect_transform, [0.0, 1.0]);
                self.set_size_delta(rect_transform, cell_size);
            }
            return Ok(());
        }
        let x = self.rect(c.node).size()[0];
        let y = self.rect(c.node).size()[1];
        let mut num = 1;
        let mut num2 = 1;
        if grid.constraint == Constraint::FixedColumnCount {
            num = grid.constraint_count;
            if count > num {
                num2 = div(count, num)? + i32::from(rem(count, num)? > 0);
            }
        } else if grid.constraint != Constraint::FixedRowCount {
            num = if !(cell_size[0] + spacing[0] <= 0.0) {
                mathf::max_int(1, mathf::floor_to_int((x - padding.horizontal() as f32 + spacing[0] + 0.001) / (cell_size[0] + spacing[0])))
            } else {
                i32::MAX
            };
            num2 = if !(cell_size[1] + spacing[1] <= 0.0) {
                mathf::max_int(1, mathf::floor_to_int((y - padding.vertical() as f32 + spacing[1] + 0.001) / (cell_size[1] + spacing[1])))
            } else {
                i32::MAX
            };
        } else {
            num2 = grid.constraint_count;
            if count > num2 {
                num = div(count, num2)? + i32::from(rem(count, num2)? > 0);
            }
        }
        let num3 = grid.start_corner % 2;
        let num4 = grid.start_corner / 2;
        let (num5, num6, num7);
        if grid.start_axis_horizontal {
            num5 = num;
            num6 = mathf::clamp_int(num, 1, count);
            num7 = if grid.constraint != Constraint::FixedRowCount { mathf::clamp_int(num2, 1, mathf::ceil_to_int(count as f32 / num5 as f32)) } else { mathf::min_int(num2, count) };
        } else {
            num5 = num2;
            num7 = mathf::clamp_int(num2, 1, count);
            num6 = if grid.constraint != Constraint::FixedColumnCount { mathf::clamp_int(num, 1, mathf::ceil_to_int(count as f32 / num5 as f32)) } else { mathf::min_int(num, count) };
        }
        let vector: Vec2 = [num6 as f32 * cell_size[0] + (num6 - 1) as f32 * spacing[0], num7 as f32 * cell_size[1] + (num7 - 1) as f32 * spacing[1]];
        let vector2: Vec2 = [self.get_start_offset(c, 0, vector[0]), self.get_start_offset(c, 1, vector[1])];
        let mut num8 = 0;
        if count > grid.constraint_count && mathf::ceil_to_int(count as f32 / num5 as f32) < grid.constraint_count {
            num8 = grid.constraint_count - mathf::ceil_to_int(count as f32 / num5 as f32);
            num8 += mathf::floor_to_int(num8 as f32 / (num5 as f32 - 1.0));
            if rem(count, num5)? == 1 {
                num8 += 1;
            }
        }
        for j in 0..count {
            let (mut num9, mut num10);
            if grid.start_axis_horizontal {
                if grid.constraint == Constraint::FixedRowCount && count - j <= num8 {
                    num9 = 0;
                    num10 = grid.constraint_count - (count - j);
                } else {
                    num9 = rem(j, num5)?;
                    num10 = div(j, num5)?;
                }
            } else if grid.constraint == Constraint::FixedColumnCount && count - j <= num8 {
                num9 = grid.constraint_count - (count - j);
                num10 = 0;
            } else {
                num9 = div(j, num5)?;
                num10 = rem(j, num5)?;
            }
            if num3 == 1 {
                num9 = num6 - 1 - num9;
            }
            if num4 == 1 {
                num10 = num7 - 1 - num10;
            }
            let child = rect_children[j as usize];
            self.set_child_along_axis(child, 0, vector2[0] + (cell_size[0] + spacing[0]) * num9 as f32, cell_size[0]);
            self.set_child_along_axis(child, 1, vector2[1] + (cell_size[1] + spacing[1]) * num10 as f32, cell_size[1]);
        }
        Ok(())
    }
}
