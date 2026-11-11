//! `NeonSign`'s per-frame colours and animation speed.

/// `ProtoBuf.NeonSign.Lights`: four corner colours, RGBA.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Lights {
    pub top_left: [f32; 4],
    pub top_right: [f32; 4],
    pub bottom_left: [f32; 4],
    pub bottom_right: [f32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Neon {
    /// `frameLighting`; `None` until the first colour update (`Save` then writes an empty list).
    pub frame_lighting: Option<Vec<Lights>>,
    pub current_frame: i32,
    pub animation_speed: f32,
}

impl Default for Neon {
    fn default() -> Self {
        Self { frame_lighting: None, current_frame: 0, animation_speed: 1.0 }
    }
}

/// port: NeonSign.EnsureInitialized — `Color.clear` lights up to `paintableSources.Length`.
pub fn ensure_lights(n: &mut Neon, frames: usize) -> &mut Vec<Lights> {
    let l = n.frame_lighting.get_or_insert_with(Vec::new);
    if l.len() < frames {
        l.resize(frames, Lights::default());
    }
    l
}

/// port: NeonSign.ClampColor — NaN → 0, else `Mathf.Clamp01`.
pub fn clamp_color(c: [f32; 4]) -> [f32; 4] {
    c.map(|x| if x.is_nan() { 0.0 } else { x.clamp(0.0, 1.0) })
}

/// port: NeonSign.SetAnimationSpeed's state — `Mathf.Clamp(f, 0.5, 5)` unless NaN; false: ignored.
pub fn set_animation_speed(n: &mut Neon, f: f32) -> bool {
    let f = f.clamp(0.5, 5.0);
    if f.is_nan() {
        return false;
    }
    n.animation_speed = f;
    true
}
