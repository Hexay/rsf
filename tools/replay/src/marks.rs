//! The replayed window from `rsf.mark` markers (docs/design/BOTFARM.md § Markers): `--from-mark`
//! opens it at the first marker with that label, `--to-mark` closes it at the first one after.

use capdiff::session::Mark;

/// `(start, end)` unix seconds; `None` for an open side.
pub fn window(marks: &[Mark], from: Option<&str>, to: Option<&str>) -> Result<(Option<f64>, Option<f64>), String> {
    let find = |label: &str, after: f64| {
        marks
            .iter()
            .find(|m| m.label == label && m.t >= after)
            .map(|m| m.t)
            .ok_or_else(|| {
                let have: Vec<&str> = marks.iter().map(|m| m.label.as_str()).collect();
                format!("no marker {label:?} after {after:.3}; the capture has {have:?}")
            })
    };
    let start = from.map(|l| find(l, f64::NEG_INFINITY)).transpose()?;
    let end = to.map(|l| find(l, start.unwrap_or(f64::NEG_INFINITY))).transpose()?;
    Ok((start, end))
}

/// Vanilla's last net id given at the `from` marker, when the capture records it.
pub fn uid_at(marks: &[Mark], from: Option<&str>) -> Option<u64> {
    marks.iter().find(|m| Some(m.label.as_str()) == from)?.uid
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(label: &str, t: f64) -> Mark {
        Mark { t, label: label.into(), uid: None }
    }

    #[test]
    fn the_end_marker_is_the_first_after_the_start() -> Result<(), String> {
        let marks = [m("b", 1.0), m("a", 2.0), m("b", 3.0), m("a", 4.0)];
        assert_eq!(window(&marks, Some("a"), Some("b"))?, (Some(2.0), Some(3.0)));
        assert_eq!(window(&marks, None, Some("b"))?, (None, Some(1.0)));
        assert_eq!(window(&marks, Some("b"), None)?, (Some(1.0), None));
        assert!(window(&marks, Some("c"), None).is_err());
        Ok(())
    }
}
