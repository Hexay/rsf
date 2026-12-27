use super::Rec;

pub const KIND: &str = "fish_order";

/// `FishLookup.AvailableFish` at mark `from` (tools/tap FishTap), itemids in array order. Pins `clock_ticks.fish_order`.
/// `None` without a start mark, or where vanilla had not loaded the fish yet.
pub fn at_mark(recs: &[Rec], from: Option<&str>) -> Option<Vec<i32>> {
    let from = from?;
    let rec = recs.iter().find(|r| r.clock == KIND && r.label.as_deref() == Some(from))?;
    Some(rec.fish.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_marks_order() {
        let line = |label: &str, fish: &str| -> Rec {
            serde_json::from_str(&format!(r#"{{"t":1.0,"tt":1,"clock":"fish_order","label":"{label}","fish":{fish},"last":0}}"#)).unwrap()
        };
        let recs = [line("a", "[1,-2]"), line("b", "[-2,1]")];
        assert_eq!(at_mark(&recs, Some("b")), Some(vec![-2, 1]));
        assert_eq!(at_mark(&recs, Some("c")), None);
        assert_eq!(at_mark(&recs, None), None);
    }
}
