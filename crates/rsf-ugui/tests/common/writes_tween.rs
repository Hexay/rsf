//! The tween half of uioracle's `writes` scenarios (WritesTweenGen): a style's `Tween` / `Transition`, a step's `sdt`.

use rsf_ugui::*;
use serde_json::Value;

use super::{flag, float, int};

/// `Tween` and `Transition` of each style in `pre.styles`.
pub fn styles(ui: &mut Ui, styles: &Value) {
    for (i, v) in styles.as_array().unwrap().iter().enumerate() {
        ui.styles[i].tween = v.get("Tween").is_some_and(flag);
        let Some(t) = v.get("Transition") else { continue };
        let curve = t.get("Curve").map(|keys| {
            ui.tweens.curves.push(keys.as_array().unwrap().iter().map(|k| [0, 1, 2, 3].map(|i| float(&k[i]))).collect());
            ui.tweens.curves.len() - 1
        });
        ui.styles[i].transition = TweenGroup { duration: float(&t["Duration"]), ease: int(&t["Ease"]), curve };
    }
}

/// `Time.deltaTime` of a frame: `sdt`, else the frame's `dt`.
pub fn delta_time(ui: &mut Ui, frame: &Value) {
    ui.tweens.delta_time = float(frame.get("sdt").unwrap_or(&frame["dt"]));
}
