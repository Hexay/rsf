use super::Rec;

pub const KIND: &str = "overgraze_cell";

/// The `overgraze_cell` lines written at mark `from` (tools/tap GrazeTap), in `GrazedCells`'
/// enumeration order: (cell [x, z], Count, the Time.time LastGrazed holds, f32 bits). Pins
/// `clock_ticks.overgraze_cell`. A window without a start mark gets none.
pub fn at_mark(recs: &[Rec], from: Option<&str>) -> Vec<([i32; 2], i32, u32)> {
    let Some(from) = from else { return Vec::new() };
    recs.iter()
        .filter(|r| r.clock == KIND && r.label.as_deref() == Some(from))
        .filter_map(|r| Some((r.cell?, r.count?, r.last?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(label: &str, x: i32, count: i32) -> Rec {
        Rec { clock: KIND.into(), tt: Some(1), label: Some(label.into()), cell: Some([x, -x]), count: Some(count), last: Some(7), ..Default::default() }
    }

    #[test]
    fn only_the_start_marks_lines_in_order() {
        let recs = [line("a", 1, 1), line("b", 3, 2), line("b", 2, 4)];
        assert_eq!(at_mark(&recs, Some("b")), vec![([3, -3], 2, 7), ([2, -2], 4, 7)]);
        assert!(at_mark(&recs, None).is_empty());
    }
}
