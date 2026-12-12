//! `Pooltable`'s serialized table fields.

/// `pooltable.deployed`'s fields (entities.json, build 26139947); `from_fields` reads them from the prefab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PooltableParams {
    pub ball_radius: f32,
    pub table_width: f32,
    pub table_height: f32,
    pub pocket_radius: f32,
    pub mouth_width: f32,
    pub cue_ball_start_x: f32,
    pub spline_table_closeness: f32,
    pub run_walk_clipping_checks: bool,
    /// `walkAreaCheck`
    pub walk_center: rsf_physics::Vec3,
    pub walk_extents: rsf_physics::Vec3,
}

impl Default for PooltableParams {
    fn default() -> Self {
        PooltableParams {
            ball_radius: 0.02875,
            table_width: 2.18,
            table_height: 1.1,
            pocket_radius: 0.09,
            mouth_width: 0.0,
            cue_ball_start_x: -0.635,
            spline_table_closeness: 0.25,
            run_walk_clipping_checks: true,
            walk_center: rsf_physics::v3(0.0, 0.0, 0.24),
            walk_extents: rsf_physics::v3(0.275, 0.65, 0.22),
        }
    }
}

impl PooltableParams {
    /// The prefab's serialized fields (entities.json), a missing one at its default.
    pub fn from_fields(m: &serde_json::Map<String, serde_json::Value>) -> Self {
        let d = Self::default();
        let f = |k: &str, v: f32| m.get(k).and_then(serde_json::Value::as_f64).map_or(v, |x| x as f32);
        let walk = m.get("walkAreaCheck");
        let wv = |k: &str, dv: rsf_physics::Vec3| {
            let g = |a: &str, b: f32| walk.and_then(|o| o.get(k)?.get(a)?.as_f64()).map_or(b, |x| x as f32);
            rsf_physics::v3(g("x", dv.x), g("y", dv.y), g("z", dv.z))
        };
        PooltableParams {
            ball_radius: f("ballRadius", d.ball_radius),
            table_width: f("tableWidth", d.table_width),
            table_height: f("tableHeight", d.table_height),
            pocket_radius: f("pocketRadius", d.pocket_radius),
            mouth_width: f("mouthWidth", d.mouth_width),
            cue_ball_start_x: f("cueBallStartX", d.cue_ball_start_x),
            spline_table_closeness: f("splineTableCloseness", d.spline_table_closeness),
            run_walk_clipping_checks: m.get("runWalkClippingChecks").and_then(serde_json::Value::as_bool).unwrap_or(d.run_walk_clipping_checks),
            walk_center: wv("center", d.walk_center),
            walk_extents: wv("extents", d.walk_extents),
        }
    }
}
